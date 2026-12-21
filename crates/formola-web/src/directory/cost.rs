//! Disposable host-side index probe. Use --release --ignored --nocapture.
use super::*;
use std::time::Instant;

pub(super) fn fixture(n: usize) -> Directory {
    let mut pages: [Vec<_>; SHARDS] = std::array::from_fn(|_| vec![]);
    for i in 0..n {
        let id = format!("00000000-0000-4000-8000-{i:012}");
        let priority = if i % 13 == 0 { "urgent" } else { "none" };
        let status = ["todo", "progress", "review", "backlog", "done"][i % 5];
        let labels = if i % 103 == 0 { vec!["red"] } else { vec![] };
        pages[shard(&id)].push(json!([
            id,
            [
                format!("COR-{}", i + 1),
                i + 1,
                true,
                false,
                0,
                status,
                priority,
                null,
                null,
                null,
                labels,
                null,
                [],
                []
            ]
        ]));
    }
    let data = pages.map(|rows| serde_json::to_vec(&rows).unwrap());
    let mut d = Directory::new();
    let now = Instant::now();
    for row in &data {
        d.load(row).unwrap();
    }
    println!("index {n} load_us {}", now.elapsed().as_micros());
    d
}

#[test]
#[ignore = "dedicated index microbenchmark"]
fn query_cost() {
    let s = Engine::create(
        "00000000-0000-4000-8000-000000000001",
        "Fixture",
        "00000000-0000-4000-8000-000000000002",
        "00000000-0000-4000-8000-000000000003",
        "00000000-0000-4000-8000-000000000004",
    )
    .unwrap();
    let local = s.batch(true).unwrap();
    let n = std::env::var("ISSUES").map_or(10000, |n| n.parse().unwrap());
    let mut d = fixture(n);
    let compound = json!({"query":{"where":{"all":[{"any":[{"status":["todo","review"]},{"priority":["high","urgent"]}]},{"not":{"label":["red"]}}]},"groupBy":"priority","order":["status","-key"]}});
    for (name, method, params) in [
        ("first", "issue.list", json!({})),
        (
            "flat",
            "issue.list",
            json!({"sortBy":"key","groupBy":"none"}),
        ),
        ("count", "issue.count", json!({})),
        ("priority", "issue.list", json!({"priority":"urgent"})),
        ("compound", "issue.list", compound.clone()),
        ("compound_count", "issue.count", compound),
        (
            "combo",
            "issue.list",
            json!({"assignee":null,"label":"red","priority":"urgent"}),
        ),
        ("text", "issue.list", json!({"text":"rare"})),
        ("lookup", "issue.get", json!({"key":format!("COR-{n}")})),
    ] {
        let msg = serde_json::to_vec(&json!({"v":2,"id":"bench","method":method,"params":params}))
            .unwrap();
        let mut times = Vec::new();
        for i in 0..210 {
            let now = Instant::now();
            let output = d.prepare(&local, &msg).unwrap().unwrap();
            let elapsed = now.elapsed().as_nanos();
            std::hint::black_box(output);
            if i >= 10 {
                times.push(elapsed);
            }
        }
        println!("index {n} {name} {times:?}");
    }
}
