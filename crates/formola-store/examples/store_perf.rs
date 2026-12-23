//! Version 1 of the reproducible seed-41 storage probe.
//! Only pass a freshly created, disposable private workspace.
#![forbid(unsafe_code)]
use formola_store::Workspace;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[path = "support/seed.rs"]
mod seed;
use seed::reference;

fn size(path: &Path, extension: &str) -> u64 {
    let mut name = path.as_os_str().to_owned();
    name.push(extension);
    fs::metadata(name).map(|m| m.len()).unwrap_or(0)
}
fn hwm_kib() -> Option<u64> {
    fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find(|s| s.starts_with("VmHWM:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}
fn summary(mut samples: Vec<u128>) -> Value {
    samples.sort_unstable();
    let n = samples.len();
    json!({"n":n,"median_us":samples[(n-1)/2],"p95_us":samples[(95*n).div_ceil(100)-1],"max_us":samples[n-1]})
}
fn digest(hash: Sha256) -> String {
    let digest = hash.finalize();
    digest.iter().fold(String::new(), |mut text, b| {
        use std::fmt::Write;
        write!(text, "{b:02x}").expect("string write");
        text
    })
}

fn main() -> Result<()> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let count = match args.first().and_then(|s| s.to_str()) {
        Some("S") => 100_u32,
        Some("M") => 10_000,
        Some("L") => 100_000,
        _ => {
            return Err(
                "usage: store_perf S|M|L [empty-private-database expected-workspace-uuid]".into(),
            );
        }
    };
    let temp = tempfile::tempdir()?;
    let (path, mut w) = match args.as_slice() {
        [_] => {
            let p = temp.path().join("workspace.db");
            let w = Workspace::create(&p, "Core")?;
            (p, w)
        }
        [_, path, id] => {
            let p = Path::new(path).to_owned();
            let w = Workspace::open(&p, id.to_str().ok_or("invalid workspace id")?)?;
            (p, w)
        }
        _ => return Err("unexpected arguments".into()),
    };
    if w.state()?.head() != 0 || w.sync_record()?.0 != 0 || !w.can_delegate()? {
        return Err("requires empty synthetic local workspace".into());
    }
    let mut timings = [Vec::new(), Vec::new(), Vec::new()];
    let mut hash = Sha256::new();
    let started = Instant::now();
    let mut max_wal = 0;
    for i in 1..=count {
        let (issue, fields, edits) = seed::issue(i);
        // Hash the deterministic fixture only. Workspace identity, timestamps
        // and platform-generated revisions vary between independent runs.
        hash.update(serde_json::to_vec(&json!([issue, fields, edits]))?);
        hash.update(b"\n");
        let mut previous = Value::Null;
        for (step, times) in timings.iter_mut().enumerate() {
            let mut params =
                json!({"issue":issue,"incarnation":w.incarnation(),"op":reference(i,step as u8+1)});
            let method = if step == 0 {
                params["fields"] = fields.clone();
                "issue.create"
            } else {
                params["expected"] = previous["revision"].clone();
                params["patch"] = edits[step - 1].clone();
                "issue.update"
            };
            let start = Instant::now();
            previous = w.execute(method, &params, &|| false)?;
            if i > 10 {
                times.push(start.elapsed().as_micros())
            }
        }
        if i.is_multiple_of(100) {
            max_wal = max_wal.max(size(&path, "-wal"));
        }
    }
    let fill_ms = started.elapsed().as_millis();
    let id = w.workspace().to_owned();
    let wal = w.checkpoint()?;
    let db = size(&path, "");
    let sidecars =
        size(&path, "-shm") + size(&path, "-wal") + size(&path, ".lease") + size(&path, ".floor");
    drop(w);
    let start = Instant::now();
    let mut w = Workspace::open(&path, &id)?;
    let open_ms = start.elapsed().as_millis();
    let mut reads = json!({});
    let select = json!({"issue":reference(1,0)});
    let cases = [
        ("get", "issue.get", select.clone()),
        (
            "compound",
            "issue.list",
            json!({"query":{"where":{"all":[{"any":[{"status":["todo","review"]},{"priority":["high","urgent"]}]},{"not":{"label":["label-04"]}}]},"groupBy":"priority","order":["status","-key"]}}),
        ),
        ("history", "issue.history", select),
        (
            "filter",
            "issue.list",
            json!({"label":"label-03","limit":50}),
        ),
        (
            "search",
            "issue.list",
            json!({"text":"needle41","showDone":true,"limit":1,"sortBy":"key","groupBy":"none"}),
        ),
    ];
    for (key, method, p) in cases {
        let mut samples = Vec::new();
        let mut first = 0;
        for i in 0..210 {
            let start = Instant::now();
            let result = w.query(method, &p, &|| false)?;
            if i == 0 {
                first = start.elapsed().as_micros();
            } else if i >= 10 {
                samples.push(start.elapsed().as_micros())
            }
            if key == "compound"
                && (result["counts"]["total"] != count * 3 / 4
                    || result["items"].as_array().is_none_or(|v| v.len() != 50))
            {
                return Err("unexpected compound page".into());
            }
            if key == "search" && result["items"].as_array().is_none_or(|v| v.len() != 1) {
                return Err("unexpected match count".into());
            }
        }
        reads[key] = summary(samples);
        reads[key]["first_us"] = json!(first);
    }
    // The status-grouped order puts every seeded hit after the open issues.
    // Include all empty continuations when measuring the first distant hit.
    let search_start = Instant::now();
    let mut pages = 0u32;
    let mut args = json!({"text":"needle41","showDone":true,"limit":1});
    loop {
        pages += 1;
        let p = w.query("issue.list", &args, &|| false)?;
        if p["items"].as_array().is_some_and(|v| !v.is_empty()) {
            break;
        }
        if !p["next"].is_string() || pages > count {
            return Err("missing continuation".into());
        }
        args["cursor"] = p["next"].clone();
    }
    let distant = search_start.elapsed().as_micros();
    let mut filter = json!({"text":"needle41","showDone":true});
    let count_start = Instant::now();
    let mut count_pages = 0u32;
    let matches = loop {
        count_pages += 1;
        if count_pages > count {
            return Err("nonterminating count".into());
        }
        let page = w.query("issue.count", &filter, &|| false)?;
        if page["next"].is_null() {
            break page;
        }
        filter["cursor"] = page["next"].clone();
    };
    let count_us = count_start.elapsed().as_micros();
    if matches["counts"]["total"] != count / 100 {
        return Err("unexpected full search count".into());
    }
    let counts = w.query("issue.count", &json!({"showDone":true}), &|| false)?;
    if counts["counts"]["total"] != count || counts["counts"]["open"] != count * 4 / 5 {
        return Err("unexpected final counts".into());
    }
    let [creates, edits, last] = timings;
    let hwm = hwm_kib();
    let start = Instant::now();
    w.verify()?;
    println!(
        "{}",
        json!({"version":1,"seed":41,"issues":count,"fixture_sha256":digest(hash),
        "debug":cfg!(debug_assertions),"fill_ms":fill_ms,"reopen_ms":open_ms,
        "db_bytes":db,"sidecars_bytes":sidecars,"sampled_max_wal_bytes":max_wal,
        "checkpoint":wal,"process_hwm_kib":hwm,"verify_ms":start.elapsed().as_millis(),"reads":reads,"distant_hit_us":distant,"distant_pages":pages,"count_us":count_us,"count_pages":count_pages,
        "create":summary(creates),"edit":summary(edits),"complete_or_relabel":summary(last)})
    );
    Ok(())
}
