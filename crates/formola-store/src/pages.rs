const TOMBSTONES: &str = "SELECT * FROM records INDEXED BY tombstones WHERE kind IN ('comment','issue') AND CASE WHEN json_valid(CAST(payload AS TEXT)) THEN json_extract(CAST(payload AS TEXT),'$.deleted_at') END <= ?";
// Revision-scoped reads. No SQL predicate decides a command. All canonical
// values and all continuations come from the same reducer as other hosts.
use super::*;
use formola_core::query::{self, Field, Filter, Grouping, Sort, Totals};
use formola_core::{Segment, Selection, StorageRow, Window};
use rusqlite::{OptionalExtension, params_from_iter, types::Value as Param};
use std::collections::BTreeSet;

#[cfg(test)]
thread_local!(pub(super) static RECORD_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

pub(super) fn record(row: &rusqlite::Row<'_>) -> Result<StorageRow> {
    #[cfg(test)]
    RECORD_READS.set(RECORD_READS.get() + 1);
    let r = StorageRow {
        kind: row.get(0)?,
        id: row.get(1)?,
        data: row.get(2)?,
    };
    if row.get_ref(3)?.as_blob().ok() != Some(sql::checksum(&r.kind, &r.id, &r.data).as_slice()) {
        return Err(Error::storage());
    }
    Ok(r)
}
pub(super) fn lookup(db: &Connection, kind: &str, id: &str) -> Result<Option<StorageRow>> {
    let mut stmt = db.prepare_cached("SELECT * FROM records WHERE kind=? AND id=?")?;
    let mut rows = stmt.query([kind, id])?;
    rows.next()?.map(record).transpose()
}
pub(super) fn base(db: &Connection) -> Result<Vec<StorageRow>> {
    Ok(vec![lookup(db, "local", "0")?.ok_or_else(Error::storage)?])
}
pub(super) fn people(db: &Connection, rows: &mut Vec<StorageRow>) -> Result<()> {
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
    let Some(cutoff) = formola_core::Segment::retention_cutoff(now) else {
        return Ok(false);
    };
    let mut stmt = db.prepare(TOMBSTONES)?;
    let mut r = stmt.query([cutoff])?;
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
    source: Source<'_>,
    method: &str,
    p: &Value,
) -> Result<Option<(Value, bool, String)>> {
    let mut rows = base(db)?;
    people(db, &mut rows)?;
    if let Some(op) = p["op"].as_str() {
        for kind in ["event", "receipt"] {
            if let Some(row) = lookup(db, kind, op)? {
                rows.push(row)
            }
        }
    }
    // The domain asks whether *any* assignment survives. Supply one witness
    // including hidden tags and Trash. Never rely on the displayed cycle.
    if method == "workspace.update" && p["patch"].get("cycles").is_some() {
        let mut stmt=db.prepare("SELECT * FROM records WHERE kind='issue' AND EXISTS(SELECT 1 FROM json_each(CAST(records.payload AS TEXT),'$.fields.cycle') WHERE type!='null') LIMIT 1")?;
        if let Some(r) = stmt.query([])?.next()? {
            rows.push(record(r)?)
        }
    }
    // Only select dependencies named by the method. An extraneous
    // parameter must never duplicate a calendar witness and turn a
    // command error into an apparent storage failure.
    let issue = match method {
        "workspace.update" | "person.update" | "view.put" => None,
        _ => p["issue"].as_str(),
    };
    let mut selected = issue.into_iter().collect::<BTreeSet<_>>();
    if matches!(method, "issue.create" | "comment.create")
        && let Some(id) = p[if method == "issue.create" {
            "issue"
        } else {
            "comment"
        }]
        .as_str()
    {
        selected.insert(id);
        for kind in ["comment", "retired"] {
            if let Some(r) = lookup(db, kind, id)? {
                rows.push(r)
            }
        }
    }
    match method {
        "issue.delete" | "issue.restore" => {
            if let Some(id) = issue {
                scope(db, &mut rows, id, method == "issue.restore")?;
            }
        }
        _ => {
            if method == "issue.create" {
                selected.extend(p["source"]["issue"].as_str());
                selected.extend(p["fields"]["parent"].as_str());
            } else if method == "plan.move" {
                selected.extend(p["parent"].as_str());
                selected.extend(
                    p["rewrite"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v["issue"].as_str()),
                );
            } else if method.starts_with("comment.") {
                let target = if method == "comment.create" {
                    p["replyTo"].as_str().filter(|id| p["comment"] != *id)
                } else {
                    p["comment"].as_str()
                };
                if let Some(id) = target
                    && let Some(r) = lookup(db, "comment", id)?
                {
                    rows.push(r)
                }
            }
            issues(db, &mut rows, selected.into_iter().map(String::from), false)?;
        }
    }
    let mut segment = decode(rows)?;
    if segment.shared() && !db.prepare_cached("SELECT 1 FROM sync_record")?.exists([])? {
        return Ok(None);
    }
    let before = segment.head();
    let len = history_len(db)?;
    let (receipt, delta) = match source {
        Source::Local | Source::Reviewed => segment.local_edit(c, method, p, len)?,
        Source::Grant(_) | Source::Github => segment.mediated_edit(c, method, p, len)?,
    };
    let changed = segment.head() != before;
    if changed {
        sql::save(
            db,
            segment.head(),
            delta,
            |id| Ok(segment.indexed_issue(id)?),
            true,
        )?;
        if method != "view.put" || p["scope"] != "personal" {
            sync::enqueue(db, p)?;
        }
    }
    Ok(Some((receipt, changed, segment.name().to_owned())))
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

fn comments(db: &Connection, rows: &mut Vec<StorageRow>, id: &str) -> Result<()> {
    let mut stmt=db.prepare_cached("SELECT * FROM records WHERE kind='comment' AND json_extract(CAST(payload AS TEXT),'$.issue')=?")?;
    let mut data = stmt.query([id])?;
    while let Some(r) = data.next()? {
        rows.push(record(r)?)
    }
    Ok(())
}
fn scope_ids(db: &Connection, id: &str, restore: bool) -> Result<BTreeSet<String>> {
    // Include all possible descendants (also suppressed edges) or all members
    // of the original deletion group. The reducer computes the exact scope.
    let sql = if restore {
        "SELECT id FROM records WHERE kind='issue' AND json_extract(CAST(payload AS TEXT),'$.group')=(SELECT json_extract(CAST(payload AS TEXT),'$.group') FROM records WHERE kind='issue' AND id=?)"
    } else {
        "WITH RECURSIVE plan(id) AS (SELECT ? UNION SELECT issues.id FROM issues JOIN plan ON issues.parent=plan.id) SELECT id FROM plan"
    };
    let mut stmt = db.prepare_cached(sql)?;
    let mut ids = stmt
        .query_map([id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    ids.insert(id.to_owned());
    Ok(ids)
}
fn scope(db: &Connection, rows: &mut Vec<StorageRow>, id: &str, restore: bool) -> Result<()> {
    let ids = scope_ids(db, id, restore)?;
    for key in &ids {
        comments(db, rows, key)?;
    }
    issues(db, rows, ids.into_iter(), false)
}

// Only validated fields and terms can supply syntax. IS is deliberately
// two-valued so NOT includes missing assignees, parents and cycles.
fn condition(f: &Filter, args: &mut Vec<Param>) -> String {
    match f {
        Filter::Not(child) => format!("NOT ({})", condition(child, args)),
        Filter::All(parts) | Filter::Any(parts) => {
            let op = if matches!(f, Filter::All(_)) {
                " AND "
            } else {
                " OR "
            };
            let children = parts.iter().map(|p| condition(p, args)).collect::<Vec<_>>();
            format!("({})", children.join(op))
        }
        Filter::Min(n) | Filter::Max(n) => {
            args.push(Param::Integer(*n));
            let op = if matches!(f, Filter::Min(_)) {
                ">="
            } else {
                "<="
            };
            format!("(cycle IS NOT NULL AND cycle{op}?)")
        }
        Filter::Values(field, choices) => {
            let term = match field {
                Field::Status => "status IS ?",
                Field::Priority => "priority IS ?",
                Field::Cycle => "cycle IS ?",
                Field::Assignee => "assignee IS ?",
                Field::Parent => "parent IS ?",
                Field::Key => "human_key IS ?",
                Field::Label => "id IN (SELECT issue FROM labels WHERE label=?)",
            };
            args.extend(choices.iter().map(parameter));
            format!("({})", vec![term; choices.len()].join(" OR "))
        }
    }
}
fn parameter(v: &Value) -> Param {
    if let Some(s) = v.as_str() {
        Param::Text(s.into())
    } else if let Some(n) = v.as_i64() {
        Param::Integer(n)
    } else {
        Param::Null
    }
}

fn sort_sql(q: &Selection, prefix: usize) -> String {
    const PREFIX: &str = "substr(human_key,1,instr(human_key,'-')-1)";
    const NUMBER: &str = "cast(substr(human_key,instr(human_key,'-')+1) as integer)";
    if q.order().is_empty() {
        return if q.by_key() {
            format!("{PREFIX},{NUMBER},id")
        } else {
            "seq DESC,id".into()
        };
    }
    let mut order = String::new();
    for (field, reverse) in &q.order()[prefix..] {
        let dir = if *reverse { " DESC," } else { "," };
        match field {
            Sort::Cycle => order.push_str("cycle"),
            Sort::Change => order.push_str("seq"),
            Sort::Key => {
                order.push_str(PREFIX);
                order.push_str(dir);
                order.push_str(NUMBER)
            }
            Sort::Status | Sort::Priority => {
                let (field, values) = if *field == Sort::Status {
                    ("status", query::statuses())
                } else {
                    ("priority", query::priorities())
                };
                order.push_str("CASE ");
                order.push_str(field);
                for (i, name) in values.iter().enumerate() {
                    order.push_str(&format!(" WHEN '{name}' THEN {i}"))
                }
                order.push_str(" END");
            }
        }
        order.push_str(dir)
    }
    order.push_str("id");
    order
}

fn filters(q: &Selection, stream: bool) -> (String, Vec<Param>) {
    let mut predicate = if q.trash() { "deleted=1" } else { "live=1" }.to_string();
    let mut args = vec![];
    if !q.priority().is_empty() {
        predicate.push_str(" AND priority IS ?");
        args.push(Param::Text(q.priority().to_owned()));
    }
    for (key, v) in [
        ("assignee", q.assignee()),
        ("cycle", q.cycle()),
        ("label", q.label()),
    ] {
        let Some(v) = v else { continue };
        if key == "label" {
            predicate.push_str(if stream {
                " AND EXISTS(SELECT 1 FROM labels WHERE label=? AND issue=issues.id)"
            } else {
                " AND id IN (SELECT issue FROM labels WHERE label=?)"
            })
        } else {
            predicate.push_str(&format!(" AND {key} IS ?"))
        }
        args.push(parameter(v));
    }
    if let Some(expr) = q.filter() {
        predicate.push_str(" AND ");
        predicate.push_str(&condition(expr, &mut args));
    }
    (predicate, args)
}
// Resolve the finite leading dimensions once. A page can skip entire
// partitions by cardinality, then seek in issue_number or issue_recent.
// At most six statuses times five priorities, independent of workspace size.
#[derive(Default)]
struct Distribution {
    counts: Totals,
    groups: Vec<Bucket>,
    prefix: usize,
}
struct Bucket {
    status: Option<&'static str>,
    priority: Option<&'static str>,
    n: usize,
}
impl Bucket {
    fn rank(&self) -> query::Rank<'static> {
        query::Rank {
            status: self
                .status
                .and_then(|s| Selection::position(s).ok())
                .unwrap_or(0),
            priority: self.priority.map_or(0, query::priority),
            key: None,
            cycle: None,
            sequence: 0,
        }
    }
}
fn counts(
    db: &Connection,
    q: &Selection,
    predicate: &str,
    args: &[Param],
    list: bool,
) -> Result<Distribution> {
    let mut result = Distribution::default();
    if list {
        result.prefix = q
            .order()
            .iter()
            .take_while(|(s, _)| matches!(s, Sort::Status | Sort::Priority))
            .count();
    }
    let axes = &q.order()[..result.prefix];
    let priorities = axes.iter().any(|(s, _)| *s == Sort::Priority);
    let statuses = q.grouping() == Grouping::Status || axes.iter().any(|(s, _)| *s == Sort::Status);
    let sql = if args.is_empty() && !q.trash() && !priorities {
        "SELECT status,n FROM totals".to_owned()
    } else {
        // The status index would revisit the primary tree once per match
        // to test residual facets or read priority. Walk the projection once.
        let index = if q.label().is_some() || q.filter().is_some() || priorities {
            "INDEXED BY sqlite_autoindex_issues_1"
        } else {
            ""
        };
        let priority = if priorities { ",priority" } else { "" };
        format!(
            "SELECT status,count(*){priority} FROM issues {index} WHERE {predicate} GROUP BY status{priority}"
        )
    };
    let mut stmt = db.prepare_cached(&sql)?;
    let mut rows = stmt.query(params_from_iter(args))?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        let pos = Selection::position(&key).map_err(|_| Error::storage())?;
        if !q.statuses().contains(&key.as_str()) {
            continue;
        }
        let n: usize = row.get(1)?;
        let status = statuses.then(|| query::statuses()[pos]);
        let priority = if priorities {
            let name: String = row.get(2)?;
            Some(
                *query::priorities()
                    .get(query::priority(&name))
                    .ok_or_else(Error::storage)?,
            )
        } else {
            None
        };
        result.counts.add(pos, priority.map(query::priority), n)?;
        if !list || n == 0 {
            continue;
        }
        if let Some(g) = result
            .groups
            .iter_mut()
            .find(|b| b.status == status && b.priority == priority)
        {
            g.n += n;
        } else {
            result.groups.push(Bucket {
                status,
                priority,
                n,
            });
        }
    }
    result.groups.sort_unstable_by(|a, b| {
        let (a, b) = (a.rank(), b.rank());
        let status = if q.grouping() == Grouping::Status {
            a.status.cmp(&b.status)
        } else {
            std::cmp::Ordering::Equal
        };
        status.then_with(|| q.compare(&a, &b))
    });
    Ok(result)
}

// One position only, bound to the validated opaque token. Arbitrary jumps,
// interleaved cursors and other processes always have the offset fallback.
pub(super) struct Seek {
    token: String,
    group: Option<String>,
    sequence: i64,
    id: String,
    end: usize,
}
#[derive(Default)]
pub(super) struct Hint {
    seek: std::cell::RefCell<Option<Seek>>,
    count: formola_core::CountMemo,
    // Only the last query's <=30 bucket sizes. Never retain issue rows.
    buckets: std::cell::RefCell<Option<(String, Distribution)>>,
}
fn candidates(
    db: &Connection,
    q: &Selection,
    filters: (&str, &[Param]),
    w: &mut Window,
    start: usize,
    distribution: &Distribution,
    seek: &mut Option<Seek>,
) -> Result<()> {
    let (predicate, args) = filters;
    let prior = seek.take();
    let order = sort_sql(q, distribution.prefix);
    let mask = q.mask();
    let mut left = w.end - start;
    let mut skip = start;
    let mut offset = 0;
    for &Bucket {
        status: group,
        priority,
        n,
    } in &distribution.groups
    {
        if left == 0 {
            break;
        }
        if skip >= n {
            skip -= n;
            continue;
        }
        let mut bind = args.to_vec();
        let mut status = if let Some(key) = group {
            bind.push(Param::Text(key.into()));
            "status=?".to_owned()
        } else {
            bind.extend(q.statuses().iter().map(|s| Param::Text((*s).into())));
            format!("status IN ({})", vec!["?"; q.statuses().len()].join(","))
        };
        if let Some(level) = priority {
            bind.push(Param::Text(level.into()));
            status.push_str(" AND priority=?");
        }
        let take = left.min(n - skip);
        let mut after = "";
        if skip > 0
            && let Some(h) = &prior
            && h.group.as_deref() == group
        {
            bind.extend([
                Param::Integer(h.sequence),
                Param::Integer(h.sequence),
                Param::Text(h.id.clone()),
            ]);
            after = " AND seq<=? AND (seq<? OR id>?)";
            skip = 0;
        }
        bind.extend([Param::Integer(take as i64), Param::Integer(skip as i64)]);
        let mut stmt=db.prepare_cached(&format!("SELECT id,terms,seq FROM issues WHERE {predicate} AND {status}{after} ORDER BY {order} LIMIT ? OFFSET ?"))?;
        let mut rows = stmt.query(params_from_iter(bind))?;
        for _ in 0..take {
            let row = rows.next()?.ok_or_else(Error::storage)?;
            if row.get::<_, i64>(1)? & mask == mask {
                w.ids.push((offset, row.get(0)?))
            }
            offset += 1;
            if q.order().is_empty() && !q.by_key() && start + offset == w.end {
                *seek = Some(Seek {
                    token: String::new(),
                    group: group.map(str::to_owned),
                    sequence: row.get(2)?,
                    id: row.get(0)?,
                    end: w.end,
                })
            }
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
    hint: &Hint,
) -> Result<Value> {
    let q = h.selection(c, method, p)?;
    let stream = method == "issue.count" && q.has_text();
    let (predicate, args) = filters(&q, stream);
    if stream {
        let end = q.count_end()?;
        let mut more = false;
        let (mut last, mut matches, mut scanned) = hint
            .count
            .resume(p)
            .map_or((String::new(), Totals::default(), 0), |(id, sums)| {
                (id, sums, q.start())
            });
        let mut args = args;
        args.push(Param::Text(last.clone()));
        // Force the UUID seek. With the live index SQLite sorted the entire
        // view again for each page, even when asked for the final tail.
        let mut stmt = db.prepare_cached(&format!(
            "SELECT id,terms,status,priority FROM issues INDEXED BY sqlite_autoindex_issues_1 WHERE {predicate} AND id>? ORDER BY id"
        ))?;
        let mut rows = stmt.query(params_from_iter(&args))?;
        let mask = q.mask();
        while let Some(row) = rows.next()? {
            check_cancel(cancel)?;
            let status: String = row.get(2)?;
            if !q.statuses().contains(&status.as_str()) {
                continue;
            }
            if scanned == end {
                more = true;
                break;
            }
            last = row.get(0)?;
            scanned += 1;
            if row.get::<_, i64>(1)? & mask == mask {
                let issue = lookup(db, "issue", &last)?.ok_or_else(Error::storage)?;
                if q.text_match(&issue)? {
                    let level = if q.grouping() == Grouping::Priority {
                        Some(query::priority(&row.get::<_, String>(3)?))
                    } else {
                        None
                    };
                    matches.add(Selection::position(&status)?, level, 1)?;
                }
            }
        }
        if q.start() > scanned {
            return Err(Error::new("cursor_reset"));
        }
        let w = Window {
            counts: Some(matches),
            end: scanned,
            total: scanned + usize::from(more),
            ids: vec![],
        };
        let result = h.list(c, method, p, &w)?;
        if let Some(next) = result["next"].as_str() {
            hint.count.remember(next, last, matches)
        }
        return Ok(result);
    }
    // Authorization, cursor checks and view resolution precede reuse. A
    // different reader, edit, restore or definition changes this scope.
    let mut buckets = hint.buckets.borrow_mut();
    let fresh;
    let distribution = if p.get("query").is_some() {
        let scope = h.list_scope(p);
        if buckets.as_ref().is_none_or(|(key, _)| key != &scope) {
            *buckets = Some((scope, counts(db, &q, &predicate, &args, true)?));
        }
        &buckets.as_ref().ok_or_else(Error::storage)?.1
    } else {
        fresh = counts(db, &q, &predicate, &args, method == "issue.list")?;
        &fresh
    };
    let counts = distribution.counts;
    let total = counts.total();
    let mut w = Window {
        total,
        end: 0,
        counts: (!q.has_text()).then_some(counts),
        ids: vec![],
    };
    if method == "issue.count" {
        w.end = total;
        return Ok(h.list(c, method, p, &w)?);
    }
    let (start, n) = if !q.has_text() {
        (q.start(), q.limit())
    } else if q.bounded(method, total) {
        (q.start(), 100)
    } else {
        (0, 100)
    };
    if start > total {
        return Err(Error::new("cursor_reset"));
    }
    w.end = total.min(start.saturating_add(n));
    let mut position = hint.seek.take().filter(|h| {
        q.order().is_empty() && !q.by_key() && h.end == start && p["cursor"] == h.token
    });
    candidates(
        db,
        &q,
        (&predicate, &args),
        &mut w,
        start,
        distribution,
        &mut position,
    )?;
    let page = if w.ids.is_empty() {
        h.list(c, method, p, &w)?
    } else {
        let mut rows = base(db)?;
        // One primary-key walk replaces two SQLite calls per row. UNION
        // deduplicates shared ancestors and terminates parent cycles.
        let ids = serde_json::to_string(&w.ids.iter().map(|(_, id)| id).collect::<Vec<_>>())
            .map_err(|_| Error::storage())?;
        let mut stmt = db.prepare_cached(
            "WITH RECURSIVE needed(id) AS (
            SELECT value FROM json_each(?)
            UNION SELECT issues.parent FROM needed CROSS JOIN issues
              ON issues.id=needed.id WHERE issues.parent IS NOT NULL
        ) SELECT records.* FROM needed CROSS JOIN records
          ON records.kind='issue' AND records.id=needed.id",
        )?;
        let mut data = stmt.query([ids])?;
        while let Some(row) = data.next()? {
            rows.push(record(row)?);
        }
        decode(rows)?.list(c, method, p, &w)?
    };
    if let Some(mut last) = position
        && let Some(next) = page["next"].as_str()
    {
        last.token = next.into();
        hint.seek.replace(Some(last));
    }
    Ok(page)
}

pub(super) fn query(
    db: &Connection,
    h: &Segment,
    c: &Context,
    method: &str,
    p: &Value,
    cancel: &dyn Fn() -> bool,
    hint: &Hint,
) -> Result<Value> {
    // The caller already verified this header within the same snapshot.
    // These methods either need no other rows or select their own closure.
    match method {
        "issue.list" | "issue.count" => return list(db, h, c, method, p, cancel, hint),
        "workspace.status" => return Ok(h.query(c, method, p, history_len(db)?)?),
        "workspace.settings" | "view.list" => return Ok(h.query(c, method, p, 0)?),
        _ => {}
    }
    let mut rows = base(db)?;
    let mut len = 0;
    match method {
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
        "comment.alternatives" => {
            if let Some(id) = p["comment"].as_str()
                && let Some(r) = lookup(db, "comment", id)?
            {
                let parent:String=db.prepare_cached("SELECT json_extract(CAST(payload AS TEXT),'$.issue') FROM records WHERE kind='comment' AND id=?")?.query_row([id],|r|r.get(0))?;
                rows.push(r);
                issues(db, &mut rows, std::iter::once(parent), false)?;
            }
        }
        "comment.list"
        | "issue.deletePreview"
        | "issue.get"
        | "issue.history"
        | "issue.alternatives"
        | "plan.list" => {
            let id = if let Some(key) = p["key"].as_str() {
                db.prepare_cached("SELECT id FROM issues WHERE human_key=?")?
                    .query_row([key], |r| r.get::<_, String>(0))
                    .optional()?
            } else {
                p["issue"].as_str().map(String::from)
            };
            if let Some(id) = id {
                if method == "issue.deletePreview" {
                    scope(db, &mut rows, &id, p["action"] == "restore")?;
                } else {
                    issues(
                        db,
                        &mut rows,
                        std::iter::once(id.clone()),
                        matches!(method, "issue.get" | "plan.list"),
                    )?;
                    if method == "plan.list" {
                        let mut segment = decode(rows)?;
                        let parents = segment.plan_targets(&id, h.page(method, p)?);
                        // One indexed read over this page. Descendant bodies
                        // never enter the closure, even with wide subtrees.
                        let mut stmt = db.prepare_cached(
                            "SELECT parent,id,status FROM issues
                             WHERE parent IN (SELECT value FROM json_each(?)) AND live=1",
                        )?;
                        let mut data = stmt.query([json!(parents).to_string()])?;
                        while let Some(row) = data.next()? {
                            let field = |n| row.get_ref(n)?.as_str().map_err(|_| Error::storage());
                            segment.plan_witness(field(0)?, field(1)?, field(2)?);
                        }
                        return Ok(segment.query(c, method, p, 0)?);
                    }
                    if method == "comment.list" {
                        comments(db, &mut rows, &id)?;
                    }
                }
                if method == "issue.history" {
                    history(db, &mut rows, &id, 100)?;
                }
            }
        }
        _ => return Err(Error::new("unsupported")),
    }
    Ok(decode(rows)?.query(c, method, p, len)?)
}

pub(super) fn purge(db: &Connection, now: u64) -> Result<usize> {
    let h = header(db)?;
    if h.shared() {
        return Err(Error::denied());
    }
    let Some(cutoff) = Segment::retention_cutoff(now) else {
        return Ok(0);
    };
    let mut rows = base(db)?;
    let mut affected = BTreeSet::new();
    let mut stmt = db.prepare(TOMBSTONES)?;
    let mut data = stmt.query([cutoff])?;
    while let Some(r) = data.next()? {
        let v = record(r)?;
        if v.kind == "issue" {
            affected.insert(v.id.clone());
        }
        rows.push(v)
    }
    for id in &affected {
        comments(db, &mut rows, id)?;
    }
    let mut seen = BTreeSet::new();
    rows.retain(|r| r.kind != "comment" || seen.insert(r.id.clone()));
    let mut cut = formola_core::rows::Purge::prepare(rows, now)?;
    if cut.count > 0 {
        let mut stmt = db.prepare("SELECT * FROM records WHERE kind='event'")?;
        let mut data = stmt.query([])?;
        while let Some(row) = data.next()? {
            cut.inspect_event(record(row)?)?;
        }
        sql::save(db, cut.head, cut.rows, |_| Err(Error::storage()), true)?;
    }
    Ok(cut.count)
}

impl Workspace {
    /// Read an immutable issue projection in one checked snapshot. This
    /// handle opens no service. Use a separate handle for another thread.
    pub fn read_issue(
        &mut self,
        query: &formola_core::Query,
        cancel: &dyn Fn() -> bool,
    ) -> Result<formola_core::Issue> {
        check_cancel(cancel)?;
        let (issue, name) = self.read(|db, header| {
            let mut rows = base(db)?;
            if let Some(row) = lookup(db, "issue", query.issue_id().as_str())? {
                rows.push(row);
            }
            let issue = decode(rows)?.read_issue(&Context::local("", 0), query)?;
            Ok((issue, header.name().to_owned()))
        })?;
        self.name = name;
        check_cancel(cancel)?;
        Ok(issue)
    }

    /// Commit a typed local decision with the ordinary durability, replay
    /// and cancellation rules. Save the command before calling this method.
    /// For unknown outcomes reconcile by operation ID or retry it unchanged.
    pub fn execute_command(
        &mut self,
        command: &formola_core::Command,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Value> {
        self.execute(command.method(), command.parameters(), cancel)
    }

    /// Return text for local review. The host does not touch the clipboard.
    pub fn copy_preview(&self, request: &Value) -> Result<Value> {
        use formola_core::{IssueId, Revision, preview::CopyMode};
        if !request.as_object().is_some_and(|map| {
            map.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "issue" | "expected" | "viewSequence" | "historyLimit"
                )
            })
        }) {
            return Err(Error::invalid());
        }
        let field = |key: &str| request[key].as_str().ok_or_else(Error::invalid);
        let issue = IssueId::parse(field("issue")?)?;
        let expected = Revision::parse(field("expected")?)?;
        let sequence = field("viewSequence")?
            .parse::<u64>()
            .map_err(|_| Error::invalid())?;
        if sequence.to_string() != field("viewSequence")? {
            return Err(Error::invalid());
        }
        let mode = match request.get("historyLimit") {
            Some(limit) => CopyMode::ForAi {
                history_limit: limit
                    .as_u64()
                    .filter(|v| (1..=100).contains(v))
                    .ok_or_else(Error::invalid)? as u8,
            },
            None => CopyMode::Markdown,
        };
        self.read(|db, _| {
            let mut rows = base(db)?;
            issues(
                db,
                &mut rows,
                std::iter::once(issue.as_str().to_owned()),
                true,
            )?;
            if let CopyMode::ForAi { history_limit } = mode {
                history(db, &mut rows, issue.as_str(), history_limit + 1)?;
            }
            let preview = decode(rows)?.copy_preview(
                &Context::local("", 0),
                &issue,
                &expected,
                sequence,
                mode,
            )?;
            Ok(
                json!({"text":preview.text,"provisional":preview.provisional,
                "historyTruncated":preview.history_truncated}),
            )
        })
    }

    /// Resolve from the authenticated local actor's receipts and original
    /// event witnesses. This call is read-only and never runs the commands.
    pub fn prepare_undo(&mut self, request: &Value) -> Result<Value> {
        let context = Context::local("", 0);
        let (result, name) = self.read(|db, header| {
            let targets = header.undo_targets(&context, request)?;
            let rows = undo_rows(db, targets)?;
            let value = decode(rows)?.prepare_undo(&context, request)?;
            Ok((value, header.name().to_owned()))
        })?;
        self.name = name;
        Ok(result)
    }
}

// Read the union once, including a witness used by multiple targets or a
// requested operation. Scope rows may overlap or have common ancestors.
fn undo_rows(db: &Connection, targets: Vec<formola_core::UndoTarget>) -> Result<Vec<StorageRow>> {
    let mut rows = base(db)?;
    people(db, &mut rows)?;
    let mut wanted = BTreeSet::new();
    let mut discussion = BTreeSet::new();
    let mut witnesses = BTreeSet::new();
    let mut loaded = BTreeSet::new();
    for target in targets {
        for op in [&target.original, &target.op] {
            if let Some(receipt) = lookup(db, "receipt", op)? {
                rows.push(receipt);
            }
            if let Some(event) = lookup(db, "event", op)? {
                if op == &target.original {
                    let deps = event.undo_dependencies()?;
                    witnesses.extend(deps.events);
                    if let Some(action) = deps.scope {
                        discussion.extend(scope_ids(db, &target.issue, action == "restore")?);
                    }
                }
                loaded.insert(op.clone());
                rows.push(event);
            }
        }
        wanted.insert(target.issue);
    }
    for op in witnesses.difference(&loaded) {
        if let Some(row) = lookup(db, "event", op)? {
            rows.push(row);
        }
    }
    for member in &discussion {
        comments(db, &mut rows, member)?;
    }
    wanted.extend(discussion);
    issues(db, &mut rows, wanted.into_iter(), false)?;

    if rows.len() > 2_000_000
        || rows
            .iter()
            .try_fold(0usize, |n, r| n.checked_add(r.data.len()))
            .is_none_or(|n| n > sql::MAX_STATE)
    {
        return Err(Error::limit());
    }
    Ok(rows)
}

fn history(db: &Connection, rows: &mut Vec<StorageRow>, id: &str, limit: u8) -> Result<()> {
    let mut stmt=db.prepare_cached("SELECT * FROM records WHERE kind='history' AND json_extract(CAST(payload AS TEXT),'$.issue')=? ORDER BY id DESC LIMIT ?")?;
    let mut data = stmt.query(params![id, limit])?;
    let mut history = Vec::new();
    while let Some(r) = data.next()? {
        history.push(record(r)?)
    }
    for (n, mut v) in history.into_iter().rev().enumerate() {
        v.id = format!("{n:020}");
        rows.push(v)
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_queries_reuse_the_verified_row_and_reject_damage() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Workspace::create(&dir.path().join("header.db"), "Core").unwrap();
        let reads = [
            "view.list",
            "workspace.status",
            "workspace.settings",
            "issue.count",
            "issue.list",
        ]
        .map(|method| {
            RECORD_READS.set(0);
            db.query(method, &json!({}), &|| false).unwrap();
            RECORD_READS.get()
        });
        assert_eq!(reads, [1; 5]);
        for n in 1..=14 {
            db.execute("issue.create",&json!({"incarnation":db.incarnation(),"op":random(),"issue":random(),"fields":{"title":format!("Row {n}"),"body":"x".repeat(1024)}}),&||false).unwrap();
        }
        let params = json!({"limit":3,"query":{"where":{"not":{"priority":["urgent","low"]}},"order":["cycle","-key"]}});
        RECORD_READS.set(0);
        let count = db.query("issue.count", &params, &|| false).unwrap();
        assert_eq!(count["counts"]["total"], 14);
        assert_eq!(RECORD_READS.get(), 1);
        RECORD_READS.set(0);
        let page = db.query("issue.list", &params, &|| false).unwrap();
        assert_eq!(page["items"][0]["key"], "COR-14");
        assert_eq!(page["counts"], count["counts"]);
        // One admission header, a projection header and only three issue payloads.
        assert_eq!(RECORD_READS.get(), 5);
        db.conn
            .execute(
                "UPDATE records SET checksum=zeroblob(32) WHERE kind='local'",
                [],
            )
            .unwrap();
        // Isolate the row check from the independent consistency marker.
        sql::clean(&db.conn).unwrap();
        assert_eq!(
            db.query("issue.count", &json!({}), &|| false)
                .unwrap_err()
                .code(),
            "storage"
        );
        assert!(db.suspect.get());
    }

    #[test]
    fn undo_reads_only_the_target_and_verified_operation_dependencies() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Workspace::create(&dir.path().join("bounded.db"), "Bounded").unwrap();
        let issue = random();
        let create = random();
        let edit = random();
        let inc = db.incarnation().to_owned();
        let created = db
            .execute(
                "issue.create",
                &json!({"op":create,"incarnation":inc,
            "issue":issue,"fields":{"title":"Test"}}),
                &|| false,
            )
            .unwrap();
        db.execute(
            "issue.update",
            &json!({"op":edit,"incarnation":inc,"issue":issue,
            "expected":created["revision"],"patch":{"priority":"high","status":"done"}}),
            &|| false,
        )
        .unwrap();
        for _ in 0..16 {
            db.execute(
                "issue.create",
                &json!({"op":random(),"incarnation":inc,"issue":random(),
                "fields":{"title":"Unrelated","body":"x".repeat(1024)}}),
                &|| false,
            )
            .unwrap();
        }
        let request =
            json!({"incarnation":inc,"items":[{"issue":issue,"original":edit,"op":random()}]});
        let mut rows = db
            .read(|conn, h| undo_rows(conn, h.undo_targets(&Context::local("", 0), &request)?))
            .unwrap();
        assert_eq!(rows.len(), 6);
        assert_eq!(rows.iter().filter(|r| r.kind == "event").count(), 2);
        assert_eq!(rows.iter().filter(|r| r.kind == "issue").count(), 1);
        assert!(!rows.iter().any(|r| r.kind == "history"));
        let event = rows
            .iter_mut()
            .find(|r| r.kind == "event" && r.id == edit)
            .unwrap();
        let deps = event.undo_dependencies().unwrap();
        assert_eq!(deps.events, BTreeSet::from([create.clone()]));
        event.id = random();
        assert_eq!(event.undo_dependencies().err().unwrap().code(), "storage");
        let result = db.prepare_undo(&request).unwrap();
        assert_eq!(
            result["items"][0]["command"]["params"]["patch"],
            json!({"priority":"none","status":"todo"})
        );
        // A caller reusing the witness operation must still get op_reused.
        let mut duplicate = request.clone();
        duplicate["items"][0]["op"] = json!(create);
        assert_eq!(
            db.prepare_undo(&duplicate).unwrap()["items"][0]["error"],
            "op_reused"
        );
    }
}
