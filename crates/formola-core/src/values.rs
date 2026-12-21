use super::*;
use time::{Date, Duration, Month};

pub(super) const STATUS: [&str; 6] = ["progress", "review", "todo", "backlog", "done", "canceled"];
pub(super) const PRIORITY: [&str; 5] = ["urgent", "high", "medium", "low", "none"];
pub(super) fn check(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(INVALID) }
}
pub(super) fn closed(v: &Value, names: &str) -> Result<()> {
    check(v.as_object().is_some_and(|m| {
        m.keys()
            .all(|k| names.split_ascii_whitespace().any(|x| x == k))
    }))
}
pub(super) fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().ok_or(INVALID)
}
pub(super) fn id<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    text(v, k)?.checked()
}
trait Canonical {
    fn checked(self) -> Result<Self>
    where
        Self: Sized;
}
impl Canonical for &str {
    fn checked(self) -> Result<Self> {
        check(valid_id(self))?;
        Ok(self)
    }
}
pub(super) fn title(s: &str, max: usize) -> Result<()> {
    check(
        !s.trim().is_empty()
            && s.chars().count() <= max
            && !s
                .chars()
                .any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}'),
    )
}
pub(super) fn body(s: &str) -> Result<String> {
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    check(
        s.len() <= 8192
            && !s
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\t' | '\n')),
    )?;
    Ok(s)
}
pub(super) fn date(s: &str) -> Result<Date> {
    if !s.is_ascii() || s.len() != 10 || s.as_bytes()[4] != b'-' || s.as_bytes()[7] != b'-' {
        return Err(INVALID);
    }
    let y: i32 = s[..4].parse().map_err(|_| INVALID)?;
    let m = Month::try_from(s[5..7].parse::<u8>().map_err(|_| INVALID)?).map_err(|_| INVALID)?;
    let d = Date::from_calendar_date(y, m, s[8..].parse().map_err(|_| INVALID)?)
        .map_err(|_| INVALID)?;
    check(y > 0 && d.to_string() == s)?;
    Ok(d)
}
pub(super) fn rank(v: &Value) -> Result<i64> {
    let s = v.as_str().ok_or(INVALID)?;
    let n = s.parse::<i64>().map_err(|_| INVALID)?;
    check(n.to_string() == s)?;
    Ok(n)
}
pub(super) fn feed(d: &mut Sha256, value: &[u8]) -> Result<()> {
    let len = u32::try_from(value.len()).map_err(|_| LIMIT)?;
    d.update(len.to_be_bytes());
    d.update(value);
    Ok(())
}

/// Calculate the inclusive calendar bounds for a positive cycle.
pub fn cycle_bounds(anchor: &str, length: u16, number: u32) -> Result<(Date, Date)> {
    check((1..=365).contains(&length) && (1..=i32::MAX as u32).contains(&number))?;
    let start = date(anchor)?
        .checked_add(Duration::days((i64::from(number) - 1) * i64::from(length)))
        .ok_or(INVALID)?;
    let end = start
        .checked_add(Duration::days(i64::from(length) - 1))
        .ok_or(INVALID)?;
    check(end.year() <= 9999)?;
    Ok((start, end))
}
/// Cycle windows near a trusted time, for clients to offer and label. The first holds
/// the day before `now` in UTC, so a host west of UTC still finds its local today; five
/// more follow. A client marks the current one by its own civil date. Empty when off.
/// Plain day arithmetic keeps the browser module inside its PERF-01 budget.
pub fn cycle_windows(cycles: &Value, now_secs: u64) -> Vec<Value> {
    let mut windows = Vec::new();
    let (Some(anchor), Some(length)) = (cycles["anchor"].as_str(), cycles["length"].as_u64())
    else {
        return windows;
    };
    let Ok(start) = date(anchor) else {
        return windows;
    };
    if cycles["enabled"] != true || !(1..=365).contains(&length) {
        return windows;
    }
    let elapsed = i64::from(2_440_588 + (now_secs / 86_400) as i32 - 1 - start.to_julian_day());
    let mut number = (elapsed.max(0) / length as i64 + 1) as u32;
    while windows.len() < 6 {
        // The same bounds every cycle write is checked against.
        let Ok((from, to)) = cycle_bounds(anchor, length as u16, number) else {
            break;
        };
        let mut window = serde_json::Map::new();
        window.insert("cycle".into(), number.into());
        window.insert("start".into(), from.to_string().into());
        window.insert("end".into(), to.to_string().into());
        windows.push(Value::Object(window));
        number += 1;
    }
    windows
}
/// DATA-06 allocation for a verified writer. No global counter is required.
pub fn key_number(high: u64, writer: u64, ordinal: u64) -> Result<u64> {
    let t = u128::from(writer) + u128::from(ordinal / 100);
    // Beyond this point even one full block cannot fit the signed storage bound.
    if t > 500_000_000 {
        return Err(EXHAUSTED);
    }
    let n = u128::from(high)
        + 100 * (t * (t + 1) / 2 + u128::from(writer))
        + u128::from(ordinal % 100)
        + 1;
    if n > i64::MAX as u128 {
        return Err(EXHAUSTED);
    }
    Ok(n as u64)
}

impl State {
    pub(super) fn field(&self, k: &str, v: &Value, local: bool) -> Result<Value> {
        match k {
            "title" => title(v.as_str().ok_or(INVALID)?, 240)?,
            "body" => return Ok(json!(body(v.as_str().ok_or(INVALID)?)?)),
            "labels" => {
                let a = v.as_array().ok_or(INVALID)?;
                check(a.len() <= 16)?;
                let mut unique = BTreeSet::new();
                for item in a {
                    let label = item.as_str().ok_or(INVALID)?;
                    title(label, 40)?;
                    check(unique.insert(label))?;
                }
                return Ok(json!(unique));
            }
            "status" => check(STATUS.contains(&v.as_str().ok_or(INVALID)?))?,
            "priority" => check(PRIORITY.contains(&v.as_str().ok_or(INVALID)?))?,
            "assignee" => {
                if !v.is_null() {
                    let person = v.as_str().ok_or(INVALID)?;
                    check(
                        self.people.contains_key(person)
                            && (!local || self.bindings.values().any(|(p, _)| p == person)),
                    )?;
                }
            }
            "due" => {
                if !v.is_null() {
                    date(v.as_str().ok_or(INVALID)?)?;
                }
            }
            "cycle" => {
                if !v.is_null() {
                    let num = u32::try_from(v.as_u64().ok_or(INVALID)?).map_err(|_| INVALID)?;
                    let c = self.settings.value("cycles");
                    check(!local || c["enabled"] == true)?;
                    cycle_bounds(
                        text(c, "anchor")?,
                        c["length"].as_u64().ok_or(INVALID)? as u16,
                        num,
                    )?;
                }
            }
            "placement" => {
                closed(v, "parent rank")?;
                check(v.get("parent").is_some() && v.get("rank").is_some())?;
                if v["parent"].is_null() {
                    check(v["rank"].is_null())?;
                } else {
                    id(v, "parent")?;
                    rank(&v["rank"])?;
                }
            }
            "github" => observation(v)?,
            "life" => check(v == "live" || v == "deleted")?,
            _ => return Err(INVALID),
        }
        Ok(v.clone())
    }
    pub(super) fn content(&self, v: &Value) -> Result<Value> {
        closed(v, "body mentions")?;
        let s = body(text(v, "body")?)?;
        check(!s.trim().is_empty())?;
        let a = v["mentions"].as_array().ok_or(INVALID)?;
        check(a.len() <= 32)?;
        let mut end = 0;
        for m in a {
            closed(m, "start end person")?;
            check(self.people.contains_key(id(m, "person")?))?;
            let start =
                usize::try_from(m["start"].as_u64().ok_or(INVALID)?).map_err(|_| INVALID)?;
            check(start >= end)?;
            end = usize::try_from(m["end"].as_u64().ok_or(INVALID)?).map_err(|_| INVALID)?;
            check(start < end && s.get(start..end).is_some())?;
        }
        Ok(json!({"body":s,"mentions":a}))
    }
    pub(super) fn setting(&self, k: &str, v: &Value, update: bool) -> Result<()> {
        match k {
            "name" => title(v.as_str().ok_or(INVALID)?, 240)?,
            "cycles" => {
                closed(v, "enabled anchor length")?;
                let enabled = v["enabled"].as_bool().ok_or(INVALID)?;
                let length = v["length"].as_u64().ok_or(INVALID)?;
                check((1..=365).contains(&length) && v.get("anchor").is_some())?;
                if enabled || !v["anchor"].is_null() {
                    date(text(v, "anchor")?)?;
                }
                let old = self.settings.value(k);
                if update
                    && (old["anchor"] != v["anchor"] || old["length"] != v["length"])
                    // Preserve the dates of every surviving assignment, including
                    // one hidden by a concurrently authored unplanned choice.
                    && self.issues.values().any(Record::assigned_cycle)
                {
                    return Err(CONFLICT);
                }
            }
            "views" => views::catalog(v)?,
            "palette" => {
                let entries = v.as_object().ok_or(INVALID)?;
                check(entries.len() <= 256)?;
                for (label, token) in entries {
                    title(label, 40)?;
                    check(matches!(
                        token.as_str(),
                        Some(
                            "neutral"
                                | "red"
                                | "orange"
                                | "yellow"
                                | "green"
                                | "teal"
                                | "blue"
                                | "purple"
                                | "pink"
                        )
                    ))?;
                }
            }
            "membersMayPublish" | "publishing" => check(v.is_boolean())?,
            _ => return Err(INVALID),
        }
        Ok(())
    }
}
pub(super) fn profile_field(f: &str, v: &Value) -> Result<()> {
    match f {
        "name" => title(v.as_str().ok_or(INVALID)?, 80),
        "avatar" => check(v.is_null() || v.as_str().is_some_and(valid_id)),
        _ => Err(INVALID),
    }
}

/// Only the verified adapter may construct these observations. They contain
/// stable Git identifiers and aggregate counts, never credentials or URLs.
pub(super) fn observation(v: &Value) -> Result<()> {
    fn decimal(v: &Value, k: &str) -> Result<()> {
        let id = text(v, k)?;
        check(
            id.parse::<u64>()
                .is_ok_and(|n| n > 0 && id == n.to_string()),
        )
    }
    fn sha(v: &Value) -> Result<()> {
        let s = text(v, "sha")?;
        check(
            s.len() == 40
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        )
    }
    closed(v, "repository branch base sha events pullRequests checked")?;
    check(v.get("checked").is_none_or(Value::is_u64))?;
    decimal(v, "repository")?;
    for k in ["base", "branch"] {
        let name = text(v, k)?;
        title(name, 255)?;
        check(
            !name.starts_with(['-', '/'])
                && !name.ends_with(['.', '/'])
                && !name.contains("..")
                && !name.contains("@{")
                && !name.contains("//")
                && !name.contains([' ', '~', '^', ':', '?', '*', '[', '\\']),
        )?;
    }
    sha(v)?;
    let events = v["events"].as_array().ok_or(INVALID)?;
    let mut keys = BTreeSet::new();
    check(events.len() <= 512)?;
    for event in events {
        let key = event.as_str().ok_or(INVALID)?;
        title(key, 256)?;
        check(keys.insert(key))?;
    }
    let prs = v["pullRequests"].as_array().ok_or(INVALID)?;
    check(prs.len() <= 64)?;
    let mut ids = BTreeSet::new();
    for pr in prs {
        closed(pr, "id number state sha draft additions deletions checks")?;
        if let Some(counts) = pr.get("checks") {
            closed(counts, "total passed failed")?;
            let total = counts["total"].as_u64().ok_or(INVALID)?;
            check(
                counts["passed"]
                    .as_u64()
                    .ok_or(INVALID)?
                    .checked_add(counts["failed"].as_u64().ok_or(INVALID)?)
                    .is_some_and(|n| n <= total),
            )?;
        }
        decimal(pr, "id")?;
        decimal(pr, "number")?;
        check(ids.insert(text(pr, "id")?))?;
        sha(pr)?;
        check(
            matches!(text(pr, "state")?, "open" | "closed" | "merged")
                && pr["draft"].is_boolean()
                && pr["additions"].is_u64()
                && pr["deletions"].is_u64(),
        )?;
    }
    Ok(())
}
pub(super) fn github_patch(patch: &Value) -> Result<()> {
    closed(patch, "github assignee status")?;
    observation(&patch["github"])?;
    match patch.get("status") {
        Some(v) if v == "progress" => {
            id(patch, "assignee")?;
            Ok(())
        }
        Some(v) if v == "review" || v == "done" => check(patch.get("assignee").is_none()),
        None => check(patch.get("assignee").is_none()),
        _ => Err(DENIED),
    }
}

impl Record {
    pub(super) fn assigned_cycle(&self) -> bool {
        self.fields
            .get("cycle")
            .is_some_and(|tags| tags.values().any(|cycle| !cycle.is_null()))
    }
}
