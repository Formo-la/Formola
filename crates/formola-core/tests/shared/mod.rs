//! Two devices of one synthetic workspace, with fixed identities.
#![allow(dead_code)]
use formola_core::{Context, DomainEvent, Error, State};
use serde_json::{Value, json};

pub fn id(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012x}")
}
pub fn fresh() -> State {
    State::new(&id(1), "Core", &id(2), &id(3), &id(4)).unwrap()
}
pub fn ctx(n: usize) -> Context {
    Context::local(&id(n + 1000), 100)
}
pub fn query(s: &State, m: &str, p: Value) -> Value {
    s.query(&ctx(0), m, &p).unwrap()
}
pub fn issue(s: &State, i: usize) -> Value {
    query(s, "issue.get", json!({"issue":id(i)}))
}
pub fn apply(s: &mut State, m: &str, op: usize, mut p: Value) -> Result<Value, Error> {
    p["incarnation"] = json!(s.incarnation());
    p["op"] = json!(id(op));
    s.apply(&ctx(op), m, &p)
}
pub fn create(s: &mut State, n: usize) -> Value {
    apply(
        s,
        "issue.create",
        n + 100,
        json!({"issue":id(n),"fields":{"title":format!("Issue {n}")}}),
    )
    .unwrap()
}
pub fn update(s: &mut State, n: usize, op: usize, patch: Value) -> Result<Value, Error> {
    let r = issue(s, n);
    apply(
        s,
        "issue.update",
        op,
        json!({"issue":id(n),"expected":r["revision"],"patch":patch}),
    )
}
pub fn place(
    s: &mut State,
    n: usize,
    op: usize,
    parent: usize,
    rank: &str,
) -> Result<Value, Error> {
    let rev = issue(s, n)["revision"].clone();
    apply(
        s,
        "plan.move",
        op,
        json!({"issue":id(n),"expected":rev,"viewSequence":s.head().to_string(),"parent":id(parent),"rank":rank}),
    )
}
pub fn scope(s: &State, n: usize, action: &str) -> Value {
    let preview = query(
        s,
        "issue.deletePreview",
        json!({"issue":id(n),"action":action}),
    );
    let r = issue(s, n);
    json!({"issue":id(n),"expected":r["revision"],"viewSequence":preview["viewSequence"],"scopeDigest":preview["scopeDigest"],"observed":r["observed"]})
}
pub fn remote_event(s: &State, op: usize) -> DomainEvent {
    s.event(&id(op)).unwrap()
}
pub fn deliver(s: &mut State, e: &DomainEvent, rev: usize) -> Result<(), Error> {
    s.replay(&ctx(rev).authenticated(e.actor(), e.device()), e)
}
pub fn pair() -> (State, State) {
    let mut a = fresh();
    create(&mut a, 10);
    create(&mut a, 11);
    a.bind(&id(2), &id(3), "Me", 0).unwrap();
    a.bind(&id(5), &id(6), "QA", 1).unwrap();
    let cut = a.checkpoint();
    assert_eq!(cut["history"], json!([]));
    assert_eq!(cut["events"], json!({}));
    assert!(!cut.to_string().contains(&id(4)));
    let b = State::join(&cut, &id(6), &id(7)).unwrap();
    (a, b)
}
