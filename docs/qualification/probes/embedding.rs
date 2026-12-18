use formola_core::{Context, Error, State};
use serde_json::json;
use std::io::{BufWriter, Write};

fn id(n: u32, slot: u32) -> String {
    format!("00000041-0000-4000-8{slot:03x}-{n:012x}")
}

fn main() -> Result<(), Error> {
    let inc = id(0, 4);
    let mut state = State::new(&id(0, 1), "Core", &id(0, 2), &id(0, 3), &inc)?;
    for i in 1..=10_000 {
        let issue = id(i, 0);
        let title = format!("{:_<64}", format!("Synthetic issue 41/{i}"));
        let label = |step| format!("label-{:02}", (i + 41 + step) % 20u32);
        let receipt = state.apply(
            &Context::local(&id(i, 11), 1),
            "issue.create",
            &json!({"issue":issue,"incarnation":inc,"op":id(i,1),"fields":{
                "title":title,"body":"a".repeat(512),"labels":[label(0)]
            }}),
        )?;
        let prefix = if i % 100 == 0 { "needle41" } else { "content" };
        let receipt = state.apply(
            &Context::local(&id(i, 12), 2),
            "issue.update",
            &json!({"issue":issue,"incarnation":inc,"op":id(i,2),"expected":receipt["revision"],
                "patch":{"body":format!("{prefix:_<512}")}
            }),
        )?;
        state.apply(
            &Context::local(&id(i, 13), 3),
            "issue.update",
            &json!({"issue":issue,"incarnation":inc,"op":id(i,3),"expected":receipt["revision"],
                "patch":if i % 5 == 0 {json!({"status":"done"})} else {json!({"labels":[label(1)]})}
            }),
        )?;
    }
    let mut out = BufWriter::new(std::io::stdout().lock());
    state.write_jsonl(|row| out.write_all(row).map_err(|_| Error::storage_error()))?;
    out.flush().map_err(|_| Error::storage_error())
}
