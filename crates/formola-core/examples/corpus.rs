#![forbid(unsafe_code)]
//! Bounded, deterministic, in-memory engine probe. No host persistence.
//! cargo run -p formola-core --example corpus --release -- 100
//! Optional second argument "journeys" includes continuation and exhaustion.
//! "adopt" times replacement by a matching shared cut, preserving local evidence.
//! "adopt-owned" additionally consumes the checkpoint at join.
//! "import" times a fresh disconnected import of the same synthetic workspace.
use formola_core::{Context, Error, State};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Instant;

const SEED: usize = 41;

fn id(index: usize) -> String {
    format!("{SEED:08x}-0000-4000-8000-{index:012x}")
}

fn create(s: &mut State, index: usize, hash: &mut Sha256) -> Result<(), Error> {
    let issue = id(index * 8);
    let label = (SEED + index) % 20;
    let title = format!("{:<64}", format!("Issue {index:06}"));
    let marker = if index.is_multiple_of(100) {
        "rare41"
    } else {
        "common"
    };
    let first = format!("{marker}{}", "A".repeat(506));
    let second = format!("{marker}{}", "B".repeat(506));
    let change = if index.is_multiple_of(5) {
        json!({"status": "done"})
    } else {
        json!({"labels":[format!("label{}",(label+1)%20)]})
    };
    let mut expected = Value::Null;
    for (offset, value) in [
        json!({"title":title,"body":first,"labels":[format!("label{label}")]}),
        json!({"body":second}),
        change,
    ]
    .into_iter()
    .enumerate()
    {
        let mut args =
            json!({"op":id(index*8+1+offset),"issue":issue,"incarnation":s.incarnation()});
        let method = if offset == 0 {
            args["fields"] = value;
            "issue.create"
        } else {
            args["patch"] = value;
            args["expected"] = expected;
            "issue.update"
        };
        args.sort_all_objects();
        hash.update(args.to_string().as_bytes());
        hash.update(b"\n");
        let context = Context::local(&id(index * 8 + 4 + offset), 100);
        let result = s.apply(&context, method, &args)?;
        expected = result["revision"].clone();
    }
    Ok(())
}

fn main() -> Result<(), Error> {
    let size = match std::env::args().nth(1).as_deref() {
        None | Some("100") => 100,
        Some("10000") => 10_000,
        Some("100000") => 100_000,
        _ => std::process::exit(2),
    };
    let mut state = State::new(&id(1), "Core", &id(2), &id(3), &id(4))?;
    let mut hash = Sha256::new();
    let setup = Instant::now();
    for i in 1..=size {
        create(&mut state, i, &mut hash)?;
    }
    let elapsed = setup.elapsed().as_micros();
    assert_eq!(state.head(), 3 * size as u64);
    let mode = std::env::args().nth(2);
    if matches!(mode.as_deref(), Some("adopt" | "adopt-owned")) {
        state.bind(&id(2), &id(3), "Owner", 0)?;
        let checkpoint = state.checkpoint();
        let start = Instant::now();
        let incoming = if mode.as_deref() == Some("adopt-owned") {
            State::join_owned(checkpoint, &id(3), &id(5))?
        } else {
            let incoming = State::join(&checkpoint, &id(3), &id(5))?;
            drop(checkpoint);
            incoming
        };
        let joined = start.elapsed().as_micros();
        let start = Instant::now();
        state.adopt(incoming, &id(6))?;
        let adopted = start.elapsed().as_micros();
        assert_eq!(state.head(), 3 * size as u64 + 1);
        state.validate()?;
        println!("join_us={joined} adopt_us={adopted} head={}", state.head());
        return Ok(());
    }
    if mode.as_deref() == Some("import") {
        let bytes = state.export_jsonl()?;
        drop(state);
        let start = Instant::now();
        let fork = State::import_jsonl(
            &bytes,
            &id(1_000_001),
            &id(1_000_002),
            &id(1_000_003),
            &id(1_000_004),
            "1234567890AB",
        )?;
        let imported = start.elapsed().as_micros();
        assert_eq!(fork.head(), 3 * size as u64);
        println!(
            "import_us={imported} bytes={} head={}",
            bytes.len(),
            fork.head()
        );
        return Ok(());
    }
    if mode.as_deref() == Some("archive") {
        use std::io::Write;
        let mut out = std::io::BufWriter::new(std::io::stdout().lock());
        state.write_archive(|line| out.write_all(line).map_err(|_| Error::storage_error()))?;
        return out.flush().map_err(|_| Error::storage_error());
    }
    let context = Context::local("", 0);
    let counts = state.query(&context, "issue.count", &json!({"showDone":true}))?;
    assert_eq!(counts["counts"]["total"], size);
    assert_eq!(counts["counts"]["open"], size - size / 5);
    let mut filter = json!({"text":"rare41","showDone":true});
    loop {
        let page = state.query(&context, "issue.count", &filter)?;
        if page["next"].is_null() {
            assert_eq!(page["counts"]["total"], size / 100);
            break;
        }
        filter["cursor"] = page["next"].clone();
    }
    println!(
        "seed={SEED} size={size} input_sha256={} setup_us={elapsed}",
        hex::encode(hash.finalize())
    );
    for (name, method, args) in [
        ("get", "issue.get", json!({"issue":id(8)})),
        ("filter", "issue.list", json!({"label":"label3"})),
        ("history", "issue.history", json!({"issue":id(8)})),
        (
            "rare",
            "issue.list",
            json!({"showDone":true,"text":"rare41"}),
        ),
        ("common", "issue.list", json!({"text":"common"})),
        ("miss", "issue.list", json!({"text":"absent"})),
    ] {
        let mut times = Vec::new();
        for _ in 0..20 {
            let start = Instant::now();
            let page = state.query(&context, method, &args)?;
            std::hint::black_box(page);
            times.push(start.elapsed().as_micros());
        }
        times.sort_unstable();
        println!(
            "probe={name} iterations=20 p50_us={} p95_us={} max_us={}",
            times[9], times[18], times[19]
        );
    }
    if mode.as_deref() == Some("journeys") {
        for (name, text, done, expected) in [
            ("distant", "rare41", true, (size / 100).min(50)),
            ("common", "common", false, 50),
            ("miss", "absent", false, 0),
        ] {
            let mut samples = Vec::new();
            for _ in 0..20 {
                let mut p = json!({"text":text, "showDone":done});
                let mut calls = 0;
                let mut items = 0;
                let start = Instant::now();
                loop {
                    p["limit"] = json!(50 - items);
                    let page = state.query(&context, "issue.list", &p)?;
                    calls += 1;
                    items += page["items"].as_array().unwrap().len();
                    if items == 50 || page["next"].is_null() {
                        break;
                    }
                    p["cursor"] = page["next"].clone();
                }
                samples.push(start.elapsed().as_micros());
                assert_eq!(items, expected);
                if samples.len() == 1 {
                    println!("journey={name} items={items} calls={calls}");
                }
            }
            println!("journey={name} samples_us={samples:?}");
        }
    }
    Ok(())
}
