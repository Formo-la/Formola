//! Rebuildable, generation-local posting lists. They contain references to
//! ordering keys only. Loading a candidate's actual record remains mandatory.
use super::*;
use formola_core::query;
#[cfg(test)]
thread_local! { pub(super) static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
use std::cmp::Ordering;
use std::ops::Bound::{Excluded, Unbounded};

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
enum Facet {
    All,
    Priority(String),
    Assignee(Option<String>),
    Cycle(Option<i64>),
    Label(String),
}

#[derive(Eq, PartialEq, Ord, PartialOrd)]
enum Column {
    Filter(bool, usize, Facet),
    Bucket(usize),
    Children(String),
    Restores(String),
    Human(String),
    Comment(String),
}

pub(super) struct Entry {
    pub id: String,
    id_order: u128,
    number: Option<(String, u64)>,
    sequence: u64,
    pub status: usize,
    pub terms: i64,
}

impl Entry {
    fn new(id: &str, item: &Item) -> Result<Rc<Self>> {
        Ok(Rc::new(Self {
            id: id.into(),
            id_order: formola_core::id_order(id).ok_or("storage")?,
            number: item.number().map(|(prefix, n)| (prefix.to_owned(), n)),
            sequence: item.sequence,
            status: Selection::position(&item.status).map_err(|_| "storage")?,
            terms: item.terms,
        }))
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Order {
    Id,
    Recent,
    Key,
}

impl Order {
    fn compare(self, a: &Entry, b: &Entry) -> Ordering {
        match self {
            Self::Id => Ordering::Equal,
            Self::Recent => b.sequence.cmp(&a.sequence),
            Self::Key => a.number.cmp(&b.number),
        }
        .then_with(|| a.id_order.cmp(&b.id_order))
    }
}

struct Rank(Order, Rc<Entry>);

impl Ord for Rank {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0
            .cmp(&other.0)
            .then_with(|| self.0.compare(&self.1, &other.1))
    }
}

impl PartialOrd for Rank {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Rank {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Rank {}

// Keep the ID tree eagerly for counts, intersections and text counts.
// Secondary order is paid for only by readers that actually request it.
// An initialized order remains current through every individual edit.
enum Members {
    One(Rc<Entry>),
    Many(Box<Posting>),
}

struct Posting {
    ids: BTreeSet<Rank>,
    recent: std::cell::OnceCell<BTreeSet<Rank>>,
    keys: std::cell::OnceCell<BTreeSet<Rank>>,
}

impl Posting {
    fn active(&mut self) -> impl Iterator<Item = (Order, &mut BTreeSet<Rank>)> {
        [
            (Order::Id, Some(&mut self.ids)),
            (Order::Recent, self.recent.get_mut()),
            (Order::Key, self.keys.get_mut()),
        ]
        .into_iter()
        .filter_map(|(order, set)| Some((order, set?)))
    }

    fn tree(&self, order: Order) -> &BTreeSet<Rank> {
        let cell = match order {
            Order::Id => return &self.ids,
            Order::Recent => &self.recent,
            Order::Key => &self.keys,
        };
        cell.get_or_init(|| {
            #[cfg(test)]
            ORDERED.set(ORDERED.get() + self.ids.len());
            let mut tree = BTreeSet::new();
            for r in &self.ids {
                tree.insert(Rank(order, r.1.clone()));
            }
            tree
        })
    }
}

#[cfg(test)]
thread_local! { pub(super) static ORDERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

impl Members {
    fn len(&self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Many(trees) => trees.ids.len(),
        }
    }

    fn insert(&mut self, row: &Rc<Entry>) -> Result<()> {
        if let Self::One(first) = self {
            *self = Self::Many(Box::new(Posting {
                ids: BTreeSet::from([Rank(Order::Id, first.clone())]),
                recent: Default::default(),
                keys: Default::default(),
            }));
        }
        if let Self::Many(trees) = self {
            for (o, tree) in trees.active() {
                if !tree.insert(Rank(o, row.clone())) {
                    return Err("storage".into());
                }
            }
        }
        Ok(())
    }

    fn remove(&mut self, row: &Rc<Entry>) -> Result<bool> {
        match self {
            Self::One(old) if old.id == row.id => Ok(true),
            Self::One(_) => Err("storage".into()),
            Self::Many(trees) => {
                for (o, tree) in trees.active() {
                    if !tree.remove(&Rank(o, row.clone())) {
                        return Err("storage".into());
                    }
                }
                if trees.ids.len() == 1 {
                    *self = Self::One(trees.ids.first().ok_or("storage")?.1.clone());
                }
                Ok(false)
            }
        }
    }

    fn scan(&self, order: Order, after: Option<&Rc<Entry>>) -> impl Iterator<Item = &Rc<Entry>> {
        let after = after.cloned();
        let rows = std::iter::once_with(move || {
            // Do not construct a secondary tree for a status that a grouped
            // window never reaches.
            let (single, range) = match self {
                Self::One(row) => (
                    after
                        .is_none_or(|a| order.compare(row, &a).is_gt())
                        .then_some(row),
                    None,
                ),
                Self::Many(trees) => {
                    let lower = after.map_or(Unbounded, |a| Excluded(Rank(order, a)));
                    (None, Some(trees.tree(order).range((lower, Unbounded))))
                }
            };
            single
                .into_iter()
                .chain(range.into_iter().flatten().map(|r| &r.1))
        })
        .flatten();
        #[cfg(test)]
        let rows = rows.inspect(|_| VISITS.set(VISITS.get() + 1));
        rows
    }

    fn contains(&self, row: &Rc<Entry>) -> bool {
        match self {
            Self::One(only) => only.id == row.id,
            Self::Many(trees) => trees.ids.contains(&Rank(Order::Id, row.clone())),
        }
    }
}

#[derive(Default)]
pub(super) struct Index {
    columns: BTreeMap<Column, Members>,
}

impl Index {
    fn ids(&self, key: Column) -> impl Iterator<Item = &str> {
        self.columns
            .get(&key)
            .into_iter()
            .flat_map(|rows| rows.scan(Order::Id, None))
            .map(|r| r.id.as_str())
    }

    pub fn children(&self, id: &str) -> impl Iterator<Item = &str> {
        self.ids(Column::Children(id.into()))
    }

    pub fn restores(&self, group: &str) -> impl Iterator<Item = &str> {
        self.ids(Column::Restores(group.into()))
    }

    pub fn bucket(&self, key: usize) -> impl Iterator<Item = &str> {
        self.ids(Column::Bucket(key))
    }

    pub fn human(&self, key: &str) -> Option<&str> {
        self.ids(Column::Human(key.into())).next()
    }

    pub fn comment(&self, key: &str) -> Option<&str> {
        self.ids(Column::Comment(key.into())).next()
    }

    fn put(&mut self, key: Column, row: &Rc<Entry>) -> Result<()> {
        let unique = matches!(key, Column::Human(_) | Column::Comment(_));
        match self.columns.entry(key) {
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert(Members::One(row.clone()));
                Ok(())
            }
            std::collections::btree_map::Entry::Occupied(mut o) if !unique => {
                o.get_mut().insert(row)
            }
            _ => Err("storage".into()),
        }
    }

    pub fn add_comment(&mut self, key: &str, owner: &str, item: &Item) -> Result<()> {
        self.put(Column::Comment(key.into()), &Entry::new(owner, item)?)
    }

    /// Comment ownership does not change on an ordinary edit. Visit those
    /// edges only when indexing a new issue or removing the entire record.
    pub fn change(&mut self, id: &str, item: &Item, remove: bool, comments: bool) -> Result<()> {
        let row = Entry::new(id, item)?;
        let mut change = |key| {
            if remove {
                if self.columns.get_mut(&key).ok_or("storage")?.remove(&row)? {
                    self.columns.remove(&key);
                }
                Ok(())
            } else {
                self.put(key, &row)
            }
        };
        change(Column::Bucket(shard(id)))?;
        change(Column::Human(item.key.clone()))?;
        if let Some(parent) = &item.parent {
            change(Column::Children(parent.clone()))?;
        }
        if let Some(group) = &item.group {
            change(Column::Restores(group.clone()))?;
        }
        if comments {
            for key in &item.comments {
                change(Column::Comment(key.clone()))?;
            }
        }
        for (trash, visible) in [(false, item.live), (true, item.deleted)] {
            if !visible {
                continue;
            }
            let mut add = |facet| change(Column::Filter(trash, row.status, facet));
            add(Facet::All)?;
            add(Facet::Priority(item.priority.clone()))?;
            add(Facet::Cycle(item.cycle))?;
            add(Facet::Assignee(item.assignee.clone()))?;
            for label in &item.labels {
                add(Facet::Label(label.clone()))?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq)]
struct Scope {
    status: Vec<&'static str>,
    trash: bool,
    filters: Vec<Facet>,
}

impl Scope {
    fn selected(q: &Selection) -> Self {
        let mut filters = Vec::new();
        if !q.priority.is_empty() {
            filters.push(Facet::Priority(q.priority.clone()));
        }
        if q.filter_assignee {
            filters.push(Facet::Assignee(q.assignee.as_str().map(String::from)));
        }
        if let Some(cycle) = &q.cycle {
            filters.push(Facet::Cycle(cycle.as_i64()));
        }
        if let Some(label) = q.label.as_ref().and_then(Value::as_str) {
            filters.push(Facet::Label(label.into()));
        }
        Self {
            status: q.statuses.clone(),
            trash: q.trash,
            filters,
        }
    }
}

#[derive(Default)]
pub(super) struct Intersection(Option<(Scope, [Option<Members>; 6])>, Option<Ordered>);

// Only references to existing posting entries survive a compound sort.
// Any directory change drops the single memo with the regular intersection.
struct Ordered {
    scope: Scope,
    filter: Option<query::Filter>,
    order: query::Order,
    grouped: bool,
    mode: Order,
    counts: [usize; 6],
    // A standalone count has no order to serve. A list can satisfy both.
    rows: Option<Vec<Rc<Entry>>>,
}

struct Match<'a>(&'a Rc<Entry>, usize, Option<i64>);
impl Match<'_> {
    fn rank(&self) -> query::Rank<'_> {
        query::Rank {
            status: self.0.status,
            priority: self.1,
            cycle: self.2,
            sequence: self.0.sequence,
            key: self.0.number.as_ref().map(|(p, n)| (p.as_str(), *n)),
        }
    }
}

pub(super) struct View<'a> {
    pub counts: [usize; 6],
    pub ordered: Option<&'a [Rc<Entry>]>,
    groups: Vec<(usize, &'a Members)>,
}

impl Index {
    pub fn select<'a>(
        &'a self,
        memo: &'a mut Intersection,
        q: &Selection,
        items: &BTreeMap<String, Item>,
        count: bool,
    ) -> Result<View<'a>> {
        let scope = Scope::selected(q);
        let reuse = memo.0.as_ref().is_some_and(|(saved, _)| saved == &scope);
        let mut counts = [0; 6];
        let mut groups = Vec::with_capacity(q.statuses.len());
        let mut next: [Option<Members>; 6] = std::array::from_fn(|_| None);
        let mut combined = false;
        let mut rest = Vec::new();
        'status: for status in &scope.status {
            let pos = Selection::position(status).map_err(code)?;
            let get = |f| self.columns.get(&Column::Filter(scope.trash, pos, f));
            let Some(all) = get(Facet::All) else { continue };
            let mut first = all;
            rest.clear();
            for filter in &scope.filters {
                let Some(rows) = get(filter.clone()) else {
                    continue 'status;
                };
                // Within a single life/status partition, an equal-sized
                // posting covers that entire partition.
                if rows.len() == all.len() {
                    continue;
                }
                if rows.len() < first.len() {
                    if first.len() != all.len() {
                        rest.push(first);
                    }
                    first = rows;
                } else {
                    rest.push(rows);
                }
            }
            if rest.is_empty() {
                counts[pos] = first.len();
                groups.push((pos, first));
            } else {
                combined = true;
                if !reuse {
                    // Exact AND needs only the narrowest posting. Cache one
                    // such intersection for repeated pages in this generation.
                    for row in first.scan(Order::Id, None) {
                        if rest.iter().all(|s| s.contains(row)) {
                            match &mut next[pos] {
                                Some(set) => set.insert(row)?,
                                slot @ None => *slot = Some(Members::One(row.clone())),
                            }
                        }
                    }
                }
            }
        }
        if combined {
            if !reuse {
                memo.0 = Some((scope.clone(), next));
            }
            for (pos, rows) in memo.0.as_ref().ok_or("storage")?.1.iter().enumerate() {
                if let Some(rows) = rows {
                    counts[pos] = rows.len();
                    groups.push((pos, rows));
                }
            }
            groups.sort_unstable_by_key(|g| g.0);
        }
        if q.filter.is_none() && (count || q.order.is_empty()) {
            return Ok(View {
                counts,
                groups,
                ordered: None,
            });
        }
        let mode = if count {
            Order::Id
        } else if q.by_key {
            Order::Key
        } else {
            Order::Recent
        };
        let grouped = q.group && !count;
        let keep = !count || !q.search.is_empty();
        let reuse = memo.1.as_ref().is_some_and(|v| {
            v.scope == scope
                && v.filter == q.filter
                && (!keep
                    || (v.rows.is_some()
                        && v.mode == mode
                        && v.order == q.order
                        && v.grouped == grouped))
        });
        if !reuse {
            let mut counts = [0; 6];
            let mut matched = Vec::new();
            for (_, members) in groups {
                for row in members.scan(Order::Id, None) {
                    let item = items.get(&row.id).ok_or("storage")?;
                    if let Some(f) = &q.filter
                        && !f.matches(&query::Facets {
                            key: &item.key,
                            status: &item.status,
                            priority: &item.priority,
                            assignee: item.assignee.as_deref(),
                            cycle: item.cycle,
                            parent: item.parent.as_deref(),
                            label: &|s| item.labels.iter().any(|l| l == s),
                        })
                    {
                        continue;
                    }
                    counts[row.status] += 1;
                    if keep {
                        matched.push(Match(row, query::priority(&item.priority), item.cycle))
                    }
                }
            }
            matched.sort_unstable_by(|a, b| {
                let group = if grouped {
                    a.0.status.cmp(&b.0.status)
                } else {
                    Ordering::Equal
                };
                group.then_with(|| {
                    if !count && !q.order.is_empty() {
                        q.compare(&a.rank(), &b.rank())
                            .then_with(|| a.0.id_order.cmp(&b.0.id_order))
                    } else {
                        mode.compare(a.0, b.0)
                    }
                })
            });
            memo.1 = Some(Ordered {
                filter: q.filter.clone(),
                order: q.order.clone(),
                scope,
                grouped,
                mode,
                counts,
                rows: keep.then(|| matched.into_iter().map(|r| r.0.clone()).collect()),
            });
        }
        let v = memo.1.as_ref().ok_or("storage")?;
        Ok(View {
            counts: v.counts,
            groups: vec![],
            ordered: v.rows.as_deref(),
        })
    }
}

impl View<'_> {
    /// Merge at most six ordered postings. Whole status groups can be
    /// skipped by cardinality. A sequential page seeks by the final candidate
    /// of its predecessor, including negatives rejected by the text mask.
    pub fn scan<'a>(
        &'a self,
        order: Order,
        grouped: bool,
        after: Option<&Rc<Entry>>,
        mut offset: usize,
    ) -> impl Iterator<Item = &'a Rc<Entry>> {
        let mut cursors = Vec::new();
        for &(pos, members) in &self.groups {
            if grouped {
                if let Some(last) = after {
                    if pos < last.status {
                        continue;
                    }
                } else if cursors.is_empty() && offset >= members.len() {
                    offset -= members.len();
                    continue;
                }
            }
            let bound = after.filter(|r| !grouped || pos == r.status);
            cursors.push(members.scan(order, bound).peekable());
        }
        let mut ordered = self.ordered.map(|rows| rows.iter());
        std::iter::from_fn(move || {
            if let Some(it) = &mut ordered {
                return it.next();
            }
            let mut best = None;
            for (i, cursor) in cursors.iter_mut().enumerate() {
                if let Some(&candidate) = cursor.peek()
                    && best.is_none_or(|(_, old)| order.compare(candidate, old).is_lt())
                {
                    best = Some((i, candidate.as_ref()));
                    if grouped {
                        break;
                    }
                }
            }
            cursors[best?.0].next()
        })
        .skip(offset)
    }
}
