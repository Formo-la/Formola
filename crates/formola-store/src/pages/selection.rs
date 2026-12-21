//! Lower one validated selection to SQLite and return a checked window to Rust.
//! Hints belong to one handle. No cross-transaction reader or second issue index.
use super::*;
use formola_core::query::{self, Field, Filter, Grouping, Sort, Totals};
use formola_core::{Selection, Window};
use rusqlite::{params_from_iter, types::Value as Param};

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
struct Seek {
    token: String,
    group: Option<String>,
    sequence: i64,
    id: String,
    end: usize,
}
#[derive(Default)]
pub(crate) struct Hint {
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
pub(super) fn list(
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
