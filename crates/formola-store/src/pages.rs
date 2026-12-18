//! Revision-scoped reads. No SQL predicate decides a command. All canonical
//! values and all continuations come from the same reducer as other hosts.
use super::*;
use formola_core::{Segment, Selection, StorageRow, Window};
use rusqlite::{OptionalExtension, params_from_iter, types::Value as Param};
use std::collections::BTreeSet;

pub(super) fn record(row: &rusqlite::Row<'_>) -> Result<StorageRow> {
    let r = StorageRow {
        kind: row.get(0)?,
        id: row.get(1)?,
        data: row.get(2)?,
    };
    if row.get::<_, Vec<u8>>(3)? != sql::checksum(&r.kind, &r.id, &r.data) {
        return Err(Error::storage());
    }
    Ok(r)
}
fn lookup(db: &Connection, kind: &str, id: &str) -> Result<Option<StorageRow>> {
    let mut stmt = db.prepare_cached("SELECT * FROM records WHERE kind=? AND id=?")?;
    let mut rows = stmt.query([kind, id])?;
    rows.next()?.map(record).transpose()
}
fn base(db: &Connection) -> Result<Vec<StorageRow>> {
    Ok(vec![lookup(db, "local", "0")?.ok_or_else(Error::storage)?])
}
fn people(db: &Connection, rows: &mut Vec<StorageRow>) -> Result<()> {
    let mut s = db.prepare_cached("SELECT * FROM records WHERE kind='person'")?;
    let mut r = s.query([])?;
    while let Some(row) = r.next()? {
        rows.push(record(row)?)
    }
    Ok(())
}
fn decode(rows: Vec<StorageRow>) -> Result<Segment> {
    Segment::read(rows).map_err(|_| Error::storage())
}
pub(super) fn header(db: &Connection) -> Result<Segment> {
    sql::consistent(db)?;
    let h = decode(base(db)?)?;
    if !db
        .prepare_cached("SELECT workspace,incarnation,person,device,head FROM metadata WHERE id=1")?
        .query_row([], |r| {
            Ok(h.matches(
                &r.get::<_, String>(0)?,
                &r.get::<_, String>(1)?,
                &r.get::<_, String>(2)?,
                &r.get::<_, String>(3)?,
                r.get(4)?,
            ))
        })?
    {
        return Err(Error::storage());
    }
    Ok(h)
}
pub(super) fn due(db: &Connection, now: u64) -> Result<bool> {
    let mut stmt=db.prepare("SELECT * FROM records INDEXED BY tombstones WHERE kind IN ('comment','issue') AND CASE WHEN json_valid(CAST(payload AS TEXT)) THEN json_extract(CAST(payload AS TEXT),'$.deleted_at') IS NOT NULL ELSE 0 END")?;
    let mut r = stmt.query([])?;
    while let Some(row) = r.next()? {
        let mut rows = base(db)?;
        rows.push(record(row)?);
        if decode(rows)?.retention_due(now) {
            return Ok(true);
        }
    }
    Ok(false)
}
pub(super) fn history_len(db: &Connection) -> Result<usize> {
    let last: Option<String> = db
        .prepare_cached("SELECT max(id) FROM records WHERE kind='history'")?
        .query_row([], |r| r.get(0))?;
    last.map_or(Ok(0), |n| {
        n.parse::<usize>()
            .ok()
            .and_then(|i| i.checked_add(1))
            .ok_or_else(Error::storage)
    })
}
pub(super) fn edit(
    db: &Connection,
    c: &Context,
    method: &str,
    p: &Value,
) -> Result<Option<(Value, bool)>> {
    if !matches!(method, "issue.create" | "issue.update" | "issue.resolve")
        || p.get("source").is_some()
        || p["fields"].get("parent").is_some()
        || db.prepare_cached("SELECT 1 FROM sync_record")?.exists([])?
    {
        return Ok(None);
    }
    let mut rows = base(db)?;
    people(db, &mut rows)?;
    for (kind, key) in [
        ("issue", "issue"),
        ("retired", "issue"),
        ("comment", "issue"),
        ("event", "op"),
        ("receipt", "op"),
    ] {
        if let Some(id) = p[key].as_str()
            && let Some(r) = lookup(db, kind, id)?
        {
            rows.push(r)
        }
    }
    let mut segment = decode(rows)?;
    if segment.shared() {
        return Ok(None);
    }
    let before = segment.head();
    let (receipt, delta) = segment.local_edit(c, method, p, history_len(db)?)?;
    let changed = segment.head() != before;
    if changed {
        sql::save(
            db,
            segment.head(),
            delta,
            |id| Ok(segment.indexed_issue(id)?),
            true,
        )?;
    }
    Ok(Some((receipt, changed)))
}

// A summary needs the whole ancestor chain for deterministic cycle breaking,
// but no siblings. Detail and plan counts additionally require direct children.
fn issues(
    db: &Connection,
    rows: &mut Vec<StorageRow>,
    ids: impl Iterator<Item = String>,
    children: bool,
) -> Result<()> {
    let mut pending = ids.collect::<Vec<_>>();
    if children {
        let mut stmt = db.prepare_cached("SELECT id FROM issues WHERE parent=?")?;
        for id in pending.clone() {
            for child in stmt.query_map([id], |r| r.get(0))? {
                pending.push(child?)
            }
        }
    }
    let mut visited = BTreeSet::new();
    let mut stmt = db.prepare_cached("SELECT parent FROM issues WHERE id=?")?;
    while let Some(id) = pending.pop() {
        if !visited.insert(id.clone()) {
            continue;
        }
        if let Some(parent) = stmt
            .query_row([&id], |r| r.get::<_, Option<String>>(0))
            .optional()?
            .flatten()
        {
            pending.push(parent)
        }
        if let Some(row) = lookup(db, "issue", &id)? {
            rows.push(row)
        }
    }
    Ok(())
}

fn filters(q: &Selection, p: &Value) -> (String, Vec<Param>) {
    let mut predicate = if q.trash { "deleted=1" } else { "live=1" }.to_string();
    let mut args = vec![];
    for (key, v) in [
        ("assignee", &q.assignee),
        ("cycle", &p["cycle"]),
        ("label", &p["label"]),
        ("priority", &p["priority"]),
    ] {
        if p.get(key).is_none() {
            continue;
        }
        if key == "label" {
            predicate.push_str(" AND id IN (SELECT issue FROM labels WHERE label=?)")
        } else {
            predicate.push_str(&format!(" AND {key} IS ?"))
        }
        args.push(if let Some(s) = v.as_str() {
            Param::Text(s.into())
        } else if let Some(n) = v.as_i64() {
            Param::Integer(n)
        } else {
            Param::Null
        });
    }
    (predicate, args)
}
fn counts(db: &Connection, q: &Selection, predicate: &str, args: &[Param]) -> Result<[usize; 6]> {
    let mut values = [0; 6];
    let sql = if args.is_empty() && !q.trash {
        "SELECT status,n FROM totals".to_owned()
    } else {
        format!("SELECT status,count(*) FROM issues WHERE {predicate} GROUP BY status")
    };
    let mut stmt = db.prepare_cached(&sql)?;
    let mut rows = stmt.query(params_from_iter(args))?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        let pos = Selection::position(&key).map_err(|_| Error::storage())?;
        if q.statuses.contains(&key.as_str()) {
            values[pos] = row.get(1)?
        }
    }
    Ok(values)
}
fn candidates(
    db: &Connection,
    q: &Selection,
    predicate: &str,
    args: &[Param],
    w: &mut Window,
    start: usize,
    counts: &[usize; 6],
) -> Result<()> {
    let order = if q.by_key {
        "substr(human_key,1,instr(human_key,'-')-1),cast(substr(human_key,instr(human_key,'-')+1) as integer),id"
    } else {
        "seq DESC,id"
    };
    let groups = if q.group {
        q.statuses.iter().copied().map(Some).collect()
    } else {
        vec![None]
    };
    let mask = q.mask();
    let mut left = w.end - start;
    let mut skip = start;
    let mut offset = 0;
    for group in groups {
        if left == 0 {
            break;
        }
        let mut bind = args.to_vec();
        let (n, status) = if let Some(key) = group {
            bind.push(Param::Text(key.into()));
            (counts[Selection::position(key)?], "status=?".to_owned())
        } else {
            bind.extend(q.statuses.iter().map(|s| Param::Text((*s).into())));
            (
                w.total,
                format!("status IN ({})", vec!["?"; q.statuses.len()].join(",")),
            )
        };
        if skip >= n {
            skip -= n;
            continue;
        }
        let take = left.min(n - skip);
        bind.extend([Param::Integer(take as i64), Param::Integer(skip as i64)]);
        let mut stmt=db.prepare_cached(&format!("SELECT id,terms FROM issues WHERE {predicate} AND {status} ORDER BY {order} LIMIT ? OFFSET ?"))?;
        let mut rows = stmt.query(params_from_iter(bind))?;
        for _ in 0..take {
            let row = rows.next()?.ok_or_else(Error::storage)?;
            if row.get::<_, i64>(1)? & mask == mask {
                w.ids.push((offset, row.get(0)?))
            }
            offset += 1;
        }
        skip = 0;
        left -= take;
    }
    if left > 0 {
        return Err(Error::storage());
    }
    Ok(())
}
fn list(
    db: &Connection,
    h: &Segment,
    c: &Context,
    method: &str,
    p: &Value,
    cancel: &dyn Fn() -> bool,
) -> Result<Value> {
    let q = h.selection(c, method, p)?;
    let (predicate, args) = filters(&q, p);
    let counts = counts(db, &q, &predicate, &args)?;
    let total = counts.iter().sum();
    let mut w = Window {
        total,
        end: 0,
        counts: q.search.is_empty().then_some(counts),
        ids: vec![],
    };
    if method == "issue.count" {
        if !q.search.is_empty() {
            let mut matches = [0usize; 6];
            let mut stmt = db.prepare_cached(&format!(
                "SELECT id,terms,status FROM issues WHERE {predicate}"
            ))?;
            let mut rows = stmt.query(params_from_iter(&args))?;
            let mask = q.mask();
            while let Some(row) = rows.next()? {
                check_cancel(cancel)?;
                if row.get::<_, i64>(1)? & mask != mask
                    || !q.statuses.contains(&row.get::<_, String>(2)?.as_str())
                {
                    continue;
                }
                let id: String = row.get(0)?;
                let mut batch = base(db)?;
                batch.push(lookup(db, "issue", &id)?.ok_or_else(Error::storage)?);
                let s = decode(batch)?;
                if s.query(c, method, p, 0)?["counts"]["total"] == 1 {
                    matches[Selection::position(s.indexed_issue(&id)?.status)?] += 1
                }
            }
            w.counts = Some(matches)
        }
        return Ok(h.list(c, method, p, &w)?);
    }
    let (start, n) = if q.search.is_empty() {
        (q.start, q.limit)
    } else if q.bounded(method, total) {
        (q.start, 100)
    } else {
        (0, 100)
    };
    if start > total {
        return Err(Error::new("cursor_reset"));
    }
    w.end = total.min(start.saturating_add(n));
    candidates(db, &q, &predicate, &args, &mut w, start, &counts)?;
    if w.ids.is_empty() {
        return Ok(h.list(c, method, p, &w)?);
    }
    let mut rows = base(db)?;
    issues(db, &mut rows, w.ids.iter().map(|(_, id)| id.clone()), false)?;
    Ok(decode(rows)?.list(c, method, p, &w)?)
}

pub(super) fn query(
    db: &Connection,
    h: &Segment,
    c: &Context,
    method: &str,
    p: &Value,
    cancel: &dyn Fn() -> bool,
) -> Result<Value> {
    let mut rows = base(db)?;
    let mut len = 0;
    match method {
        "issue.list" | "issue.count" => return list(db, h, c, method, p, cancel),
        "workspace.status" => len = history_len(db)?,
        "workspace.settings" => {}
        "people.list" | "person.alternatives" => people(db, &mut rows)?,
        "operation.get" => {
            if let Some(id) = p["op"].as_str()
                && let Some(r) = lookup(db, "receipt", id)?
            {
                rows.push(r)
            }
        }
        "changes.list" => {
            len = history_len(db)?;
            let (start, limit) = h.page(method, p)?;
            let mut stmt = db.prepare_cached(
                "SELECT * FROM records WHERE kind='history' AND id>=? ORDER BY id LIMIT ?",
            )?;
            let mut data = stmt.query(params![format!("{start:020}"), limit])?;
            let mut n = 0;
            while let Some(r) = data.next()? {
                let mut v = record(r)?;
                if v.id != format!("{:020}", start + n) {
                    return Err(Error::storage());
                }
                v.id = format!("{n:020}");
                rows.push(v);
                n += 1;
            }
        }
        "issue.get" | "issue.history" | "issue.alternatives" | "plan.list" => {
            let id = if let Some(key) = p["key"].as_str() {
                db.prepare_cached("SELECT id FROM issues WHERE human_key=?")?
                    .query_row([key], |r| r.get::<_, String>(0))
                    .optional()?
            } else {
                p["issue"].as_str().map(String::from)
            };
            if let Some(id) = id {
                issues(
                    db,
                    &mut rows,
                    std::iter::once(id.clone()),
                    matches!(method, "issue.get" | "plan.list"),
                )?;
                if method == "issue.history" {
                    let mut stmt=db.prepare_cached("SELECT * FROM records WHERE kind='history' AND json_extract(CAST(payload AS TEXT),'$.issue')=? ORDER BY id DESC LIMIT 100")?;
                    let mut data = stmt.query([id])?;
                    let mut history = vec![];
                    while let Some(r) = data.next()? {
                        history.push(record(r)?)
                    }
                    for (n, mut v) in history.into_iter().rev().enumerate() {
                        v.id = format!("{n:020}");
                        rows.push(v)
                    }
                }
            }
        }
        _ => return Ok(sql::load(db)?.query(c, method, p)?),
    }
    Ok(decode(rows)?.query(c, method, p, len)?)
}
