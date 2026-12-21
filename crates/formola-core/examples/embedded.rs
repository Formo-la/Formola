#![forbid(unsafe_code)]
//! Offline example using public types only. Deterministic IDs are fixtures.
//! A real host supplies independent, cryptographically random v4 UUIDs.
use formola_core::{
    Command, Context, DomainError, Error, Incarnation, IssueId, OperationId, Query, State, Status,
};

fn fixture(n: u8) -> String {
    format!("00000000-0000-4000-8000-{n:012x}")
}

fn main() -> Result<(), Error> {
    let key = Incarnation::parse(&fixture(4))?;
    let mut state = State::new(&fixture(1), "Core", &fixture(2), &fixture(3), key.as_str())?;
    let id = IssueId::parse(&fixture(5))?;
    let create = Command::create(
        &key,
        &OperationId::parse(&fixture(6))?,
        &id,
        "Confirm calendar bounds",
    )?;
    state.decide(&Context::local(&fixture(7), 0), &create)?;
    let read = Query::issue(id);
    let before = state.read(&Context::local("", 0), &read)?;
    assert_eq!(before.key(), "COR-1");
    // Each pull performs one authorized read. The iterator keeps the
    // definition and its continuation together, including on empty pages.
    let ctx = Context::local("", 0);
    let view = serde_json::json!({"groupBy":"priority","where":{"not":{"status":["done"]}}});
    let mut pages = formola_core::query::list_pages(view, 1, |method, params| {
        state.query(&ctx, method, params)
    });
    let page = pages.next().expect("first page")?;
    assert_eq!(page["counts"]["byPriority"]["none"], 1);
    assert!(pages.next().is_none());
    drop(pages);
    let finish = Command::set_status(
        &key,
        &OperationId::parse(&fixture(8))?,
        &before,
        Status::Done,
    );
    state.decide(&Context::local(&fixture(9), 0), &finish)?;
    let stale = Command::set_status(
        &key,
        &OperationId::parse(&fixture(10))?,
        &before,
        Status::Backlog,
    );
    assert_eq!(
        state
            .decide(&Context::local(&fixture(11), 0), &stale)
            .err()
            .map(Error::kind),
        Some(DomainError::Stale)
    );
    let after = state.read(&Context::local("", 0), &read)?;
    assert_eq!(after.status(), Status::Done);
    assert!(before.revision() != after.revision());
    Ok(())
}
