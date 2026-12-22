//! Validated extensions of Selection. The store lowers these closed terms to
//! bound SQL. The browser and embedded host evaluate them on borrowed facets.
use super::*;
use std::cmp::Ordering;

/// Traverse one inline query or saved reference without mixing its cursor
/// with another list or a count. Pass a trusted host's ordinary query call.
/// Each step validates the request at that host and reads at most one page.
/// A stale cursor or other error is returned once, never retried silently.
pub fn list_pages<E>(
    query: Value,
    limit: usize,
    read: impl FnMut(&str, &Value) -> std::result::Result<Value, E>,
) -> impl Iterator<Item = std::result::Result<Value, E>> {
    pages("issue.list", query, json!({"limit":limit}), read)
}

/// Follow the independent count traversal. Intermediate pages have null
/// counts. The final one contains the full totals, never a delta.
pub fn count_pages<E>(
    query: Value,
    read: impl FnMut(&str, &Value) -> std::result::Result<Value, E>,
) -> impl Iterator<Item = std::result::Result<Value, E>> {
    pages("issue.count", query, json!({}), read)
}

fn pages<E>(
    method: &'static str,
    query: Value,
    mut params: Value,
    mut read: impl FnMut(&str, &Value) -> std::result::Result<Value, E>,
) -> impl Iterator<Item = std::result::Result<Value, E>> {
    params["query"] = query;
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let result = read(method, &params);
        if let Ok(page) = &result
            && let Some(cursor) = page["next"].as_str()
        {
            params["cursor"] = Value::from(cursor);
        } else {
            done = true;
        }
        Some(result)
    })
}

#[derive(Debug, PartialEq, Clone)]
pub enum Filter {
    All(Vec<Self>),
    Any(Vec<Self>),
    Not(Box<Self>),
    Values(Field, Vec<Value>),
    Min(i64),
    Max(i64),
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Field {
    Status,
    Priority,
    Assignee,
    Cycle,
    Label,
    Parent,
    Key,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Sort {
    Status,
    Priority,
    Cycle,
    Key,
    Change,
}
pub(super) type Order = Vec<(Sort, bool)>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Grouping {
    Status,
    Priority,
    None,
}

pub(super) struct Plan {
    pub(super) prefill: Vec<Value>,
    pub(super) filter: Option<Filter>,
    pub(super) order: Order,
    pub(super) group: Grouping,
    pub(super) trash: bool,
    pub(super) search: String,
}

pub struct Facets<'a> {
    pub key: &'a str,
    pub status: &'a str,
    pub priority: &'a str,
    pub assignee: Option<&'a str>,
    pub cycle: Option<i64>,
    pub parent: Option<&'a str>,
    pub label: &'a dyn Fn(&str) -> bool,
}

impl Filter {
    pub fn matches(&self, r: &Facets<'_>) -> bool {
        match self {
            Self::All(xs) => xs.iter().all(|x| x.matches(r)),
            Self::Any(xs) => xs.iter().any(|x| x.matches(r)),
            Self::Not(x) => !x.matches(r),
            Self::Min(n) => r.cycle.is_some_and(|x| x >= *n),
            Self::Max(n) => r.cycle.is_some_and(|x| x <= *n),
            Self::Values(field, choices) => choices.iter().any(|v| match field {
                Field::Status => v == r.status,
                Field::Priority => v == r.priority,
                Field::Key => v == r.key,
                Field::Assignee => v.as_str() == r.assignee,
                Field::Cycle => v.as_i64() == r.cycle,
                Field::Parent => v.as_str() == r.parent,
                Field::Label => v.as_str().is_some_and(r.label),
            }),
        }
    }
}

fn cycle(v: &Value) -> Result<i64> {
    v.as_i64()
        .filter(|n| (1..=i32::MAX as i64).contains(n))
        .ok_or(INVALID)
}

struct Budget<'a> {
    nodes: usize,
    values: usize,
    person: &'a str,
}
impl Budget<'_> {
    fn expression(&mut self, v: &Value, depth: usize) -> Result<Filter> {
        self.nodes += 1;
        if self.nodes > 32 || depth > 4 {
            return Err(LIMIT);
        }
        let map = v.as_object().ok_or(INVALID)?;
        check(map.len() == 1)?;
        let (op, value) = map.iter().next().ok_or(INVALID)?;
        match op.as_str() {
            "not" => Ok(Filter::Not(Box::new(self.expression(value, depth + 1)?))),
            "any" | "all" => {
                let children = value.as_array().ok_or(INVALID)?;
                check(!children.is_empty())?;
                if children.len() > 31 {
                    return Err(LIMIT);
                }
                let children = children
                    .iter()
                    .map(|child| self.expression(child, depth + 1))
                    .collect::<Result<_>>()?;
                Ok(if op == "all" {
                    Filter::All(children)
                } else {
                    Filter::Any(children)
                })
            }
            "cycleMin" | "cycleMax" => {
                self.charge(1)?;
                let n = cycle(value)?;
                Ok(if op == "cycleMin" {
                    Filter::Min(n)
                } else {
                    Filter::Max(n)
                })
            }
            name => self.values(name, value),
        }
    }
    fn charge(&mut self, n: usize) -> Result<()> {
        check(n != 0)?;
        self.values += n;
        if self.values > 64 {
            return Err(LIMIT);
        }
        Ok(())
    }
    fn values(&mut self, name: &str, value: &Value) -> Result<Filter> {
        let choices = value.as_array().ok_or(INVALID)?;
        self.charge(choices.len())?;
        let field = match name {
            "status" => Field::Status,
            "priority" => Field::Priority,
            "assignee" => Field::Assignee,
            "label" => Field::Label,
            "key" => Field::Key,
            "cycle" => Field::Cycle,
            "parent" => Field::Parent,
            _ => return Err(INVALID),
        };
        let mut items = Vec::with_capacity(choices.len());
        for v in choices {
            let s = v.as_str().unwrap_or_default();
            match field {
                Field::Status => check(STATUS.contains(&s))?,
                Field::Priority => check(PRIORITY.contains(&s))?,
                Field::Assignee if s == "me" => {
                    items.push(Value::from(self.person));
                    continue;
                }
                Field::Assignee | Field::Parent => check(v.is_null() || valid_id(s))?,
                Field::Cycle => {
                    if !v.is_null() {
                        cycle(v)?;
                    }
                }
                Field::Key => title(s, 36)?,
                Field::Label => title(s, 40)?,
            }
            items.push(v.clone());
        }
        Ok(Filter::Values(field, items))
    }
}

// Suggest only explicit choices from the outer conjunction. Never guess
// a branch of an OR, invert a range or silently change a creation default
// that already satisfies a finite set. These are removable, not a write.
fn creation(filter: &Filter, hidden: &Value, group: &str) -> Vec<Value> {
    let terms = match filter {
        Filter::All(terms) => terms.as_slice(),
        term => std::slice::from_ref(term),
    };
    let mut fields = Vec::<Value>::new();
    for term in terms {
        let (term, negate) = match term {
            Filter::Not(inner) => (&**inner, true),
            _ => (term, false),
        };
        let Filter::Values(field, values) = term else {
            continue;
        };
        let (key, value) = match field {
            Field::Status | Field::Priority => {
                let (key, order, fallback) = if *field == Field::Status {
                    ("status", statuses(), "todo")
                } else {
                    ("priority", priorities(), "none")
                };
                let allowed = |s: &str| {
                    values.iter().any(|v| v == s) != negate
                        && (group != key
                            || !hidden.as_array().is_some_and(|a| a.iter().any(|v| v == s)))
                };
                if allowed(fallback) {
                    continue;
                }
                let Some(choice) = order.iter().find(|s| allowed(s)) else {
                    continue;
                };
                (key, json!(choice))
            }
            _ if negate => continue,
            _ => {
                let Some(v) = values.iter().find(|v| !v.is_null()) else {
                    continue;
                };
                match field {
                    Field::Assignee => ("assignee", v.clone()),
                    Field::Cycle => ("cycle", v.clone()),
                    Field::Label => ("labels", Value::Array(vec![v.clone()])),
                    _ => continue,
                }
            }
        };
        if !fields.iter().any(|f| f["field"] == key) {
            fields.push(json!({"field":key,"value":value}));
        }
    }
    fields
}

pub(super) fn compile(v: &Value, person: &str, suggest: bool) -> Result<Plan> {
    closed(v, "where order groupBy hide text view")?;
    let trash = read::option(v, "view", "active", &["active", "trash"])? == "trash";
    let group = read::option(v, "groupBy", "status", &["none", "status", "priority"])?;
    let search = read::search(v)?;
    let mut budget = Budget {
        nodes: 0,
        values: 0,
        person,
    };
    let mut filter = v
        .get("where")
        .map(|w| budget.expression(w, 0))
        .transpose()?;
    let prefill = if suggest
        && !trash
        && let Some(expr) = &filter
    {
        creation(expr, &v["hide"], group)
    } else {
        Vec::new()
    };
    if let Some(hidden) = v.get("hide") {
        check(group != "none")?;
        let values = hidden.as_array().ok_or(INVALID)?;
        check(values.len() <= 6)?;
        let exclude = Filter::Not(Box::new(budget.values(group, hidden)?));
        filter = Some(match filter {
            Some(expr) => Filter::All(vec![expr, exclude]),
            None => exclude,
        })
    }
    let mut order = Vec::new();
    if let Some(terms) = v.get("order") {
        let terms = terms.as_array().ok_or(INVALID)?;
        check((1..=3).contains(&terms.len()))?;
        for term in terms {
            let s = term.as_str().ok_or(INVALID)?;
            let name = s.strip_prefix('-').unwrap_or(s);
            let field = match name {
                "key" => Sort::Key,
                "latestChange" => Sort::Change,
                "status" => Sort::Status,
                "priority" => Sort::Priority,
                "cycle" => Sort::Cycle,
                _ => return Err(INVALID),
            };
            check(!order.iter().any(|(f, _)| *f == field))?;
            order.push((field, s != name));
        }
    } else {
        order.push((Sort::Change, true))
    }
    if group == "priority" {
        order.insert(0, (Sort::Priority, false))
    }
    Ok(Plan {
        prefill,
        filter,
        order,
        group: match group {
            "status" => Grouping::Status,
            "priority" => Grouping::Priority,
            _ => Grouping::None,
        },
        trash,
        search,
    })
}

pub fn statuses() -> &'static [&'static str] {
    &STATUS
}
pub fn priorities() -> &'static [&'static str] {
    &PRIORITY
}

/// Avoid reparsing keys for each comparison in a multi-column sort.
pub struct Rank<'a> {
    pub status: usize,
    pub priority: usize,
    pub cycle: Option<i64>,
    pub sequence: u64,
    pub key: Option<(&'a str, u64)>,
}

pub fn priority(s: &str) -> usize {
    PRIORITY
        .iter()
        .position(|p| *p == s)
        .unwrap_or(PRIORITY.len())
}

impl Selection {
    pub fn compare(&self, a: &Rank<'_>, b: &Rank<'_>) -> Ordering {
        for (term, descending) in &self.order {
            let ord = match term {
                Sort::Priority => a.priority.cmp(&b.priority),
                Sort::Status => a.status.cmp(&b.status),
                Sort::Cycle => a.cycle.cmp(&b.cycle),
                Sort::Key => a.key.cmp(&b.key),
                Sort::Change => a.sequence.cmp(&b.sequence),
            };
            if !ord.is_eq() {
                return if *descending { ord.reverse() } else { ord };
            }
        }
        Ordering::Equal
    }
}

impl Selection {
    // Pull exact conjuncts into the same postings and SQL predicates as
    // legacy requests. Never pull terms through a disjunction or negation.
    pub(super) fn extract_facets(&mut self) {
        let Some(mut expr) = self.filter.take() else {
            return;
        };
        let mut extract = |child: &Filter| {
            let Filter::Values(field, values) = child else {
                return false;
            };
            let one = values.len() == 1;
            match field {
                Field::Status => self.statuses.retain(|s| values.iter().any(|v| v == *s)),
                Field::Assignee if one && !self.filter_assignee => {
                    self.filter_assignee = true;
                    self.assignee = values[0].clone();
                }
                Field::Priority if one && self.priority.is_empty() => {
                    self.priority = values[0].as_str().unwrap_or_default().into()
                }
                Field::Cycle if one && self.cycle.is_none() => self.cycle = Some(values[0].clone()),
                Field::Label if one && self.label.is_none() => self.label = Some(values[0].clone()),
                _ => return false,
            }
            true
        };
        if let Filter::All(items) = &mut expr {
            items.retain(|item| !extract(item));
            if items.is_empty() {
                return;
            }
        } else if extract(&expr) {
            return;
        }
        self.filter = Some(expr);
    }
}

/// Bounded candidate totals for trusted indexed hosts. Priorities are
/// required only when the selected dimension is priority.
#[derive(Clone, Copy, Default)]
pub struct Totals {
    status: [usize; STATUS.len()],
    priority: [usize; PRIORITY.len()],
}
impl Totals {
    pub fn total(&self) -> usize {
        self.status.iter().sum()
    }
    pub fn add(&mut self, status: usize, priority: Option<usize>, n: usize) -> Result<()> {
        let slot = self.status.get_mut(status).ok_or(INVALID)?;
        let next = slot.checked_add(n).ok_or(LIMIT)?;
        if let Some(p) = priority {
            let sum = self.priority.get_mut(p).ok_or(INVALID)?;
            *sum = sum.checked_add(n).ok_or(LIMIT)?;
        }
        *slot = next;
        Ok(())
    }
    pub(super) fn project(&self, group: Grouping) -> Result<Value> {
        fn tally(names: &[&str], counts: &[usize]) -> Value {
            let mut out = json!({});
            for (name, n) in names.iter().zip(counts) {
                out[*name] = json!(n);
            }
            out
        }
        let mut result = json!({"total":self.total(),"open":self.status[..4].iter().sum::<usize>(),
            "byStatus":tally(&STATUS, &self.status)});
        if group == Grouping::Priority {
            check(self.total() == self.priority.iter().sum::<usize>())?;
            result["byPriority"] = tally(&PRIORITY, &self.priority);
        }
        Ok(result)
    }
}
