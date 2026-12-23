//! Shared deterministic fixture for the offline SQLite probes.
use serde_json::{Value, json};

pub fn reference(i: u32, slot: u8) -> String {
    format!("00000041-0000-4000-800{slot}-{i:012x}")
}

pub fn issue(i: u32) -> (String, Value, [Value; 2]) {
    let issue = reference(i, 0);
    let title = format!("{:_<64}", format!("Synthetic issue 41/{i}"));
    let body = format!(
        "{:_<512}",
        if i.is_multiple_of(100) {
            "needle41"
        } else {
            "content"
        }
    );
    let label = |j: u32| format!("label-{:02}", (i + 41 + j) % 20);
    let fields = json!({"title":title,"body":"a".repeat(512),"labels":[label(0)]});
    let edits = [
        json!({"body":body}),
        if i.is_multiple_of(5) {
            json!({"status":"done"})
        } else {
            json!({"labels":[label(1)]})
        },
    ];

    (issue, fields, edits)
}
