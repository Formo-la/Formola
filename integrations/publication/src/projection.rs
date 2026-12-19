//! Strict projection with exactly the service's member order.
use super::*;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Expiry {
    OneDay,
    #[default]
    SevenDays,
    ThirtyDays,
    Never,
    Preserve,
}
impl Expiry {
    pub(super) fn days(self, update: bool) -> Result<Option<Option<u8>>> {
        Ok(match self {
            Self::OneDay => Some(Some(1)),
            Self::SevenDays => Some(Some(7)),
            Self::ThirtyDays => Some(Some(30)),
            Self::Never => Some(None),
            Self::Preserve if update => None,
            Self::Preserve => return Err(Error::Invalid),
        })
    }
}

/// Only title is included by default. A choice selects an actual retained
/// candidate by operation tag. Neither free text nor a field name is exported.
#[derive(Default)]
pub struct Selection {
    pub display_key: bool,
    pub status: bool,
    pub priority: bool,
    pub description: bool,
    pub labels: bool,
    pub due: bool,
    pub plan: bool,
    pub choices: BTreeMap<(String, String), String>,
}
#[derive(Serialize)]
struct Line {
    title: String,
    status: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Fields {
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    display_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    priority: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    labels: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    due: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<Vec<Line>>,
}
#[derive(Serialize)]
struct Document {
    fields: Fields,
    #[serde(skip_serializing_if = "Option::is_none")]
    ttl: Option<Option<u8>>,
}
#[derive(Serialize)]
pub(super) struct Badge {
    pub count: u64,
    pub observed: u64,
    pub seq: u64,
}

fn string(value: Value) -> Result<String> {
    value.as_str().map(str::to_owned).ok_or(Error::Invalid)
}

impl Selection {
    fn value(&self, state: &ReadView<'_>, r: &Value, field: &str) -> Result<Value> {
        let issue = r["issue"].as_str().ok_or(Error::Invalid)?;
        let selected = self.choices.get(&(issue.into(), field.into()));
        let disputed = r["conflicts"]
            .as_array()
            .ok_or(Error::Invalid)?
            .iter()
            .any(|v| v == field);
        if !disputed {
            if selected.is_some() {
                return Err(Error::Stale);
            }
            return Ok(r[field].clone());
        }
        let tag = selected.ok_or(Error::Conflict)?;
        let mut args = json!({"issue":issue,"revision":r["revision"],"field":field,"limit":100});
        loop {
            let page = read(state, "issue.alternatives", args.clone())?;
            for row in page["items"].as_array().ok_or(Error::Invalid)? {
                if row["tags"]
                    .as_array()
                    .is_some_and(|tags| tags.iter().any(|t| t == tag))
                {
                    return Ok(row["value"].clone());
                }
            }
            if page["next"].is_null() {
                return Err(Error::Stale);
            }
            args["cursor"] = page["next"].clone();
        }
    }
    fn lines(&self, state: &ReadView<'_>, issue: &str) -> Result<Vec<Line>> {
        let mut args = json!({"issue":issue,"limit":100});
        let mut lines = Vec::new();
        let mut used = 0;
        loop {
            let page = read(state, "plan.list", args.clone())?;
            for r in page["items"].as_array().ok_or(Error::Invalid)? {
                if r["detached"] == true
                    || r["parent"] != issue
                    || self.value(state, r, "life")? != "live"
                {
                    continue;
                }
                if r["conflicts"]
                    .as_array()
                    .is_some_and(|arr| arr.iter().any(|v| v == "placement"))
                    && self.value(state, r, "placement")?["parent"] != issue
                {
                    continue;
                }
                let line = Line {
                    title: string(self.value(state, r, "title")?)?,
                    status: string(self.value(state, r, "status")?)?,
                };
                used += line.title.len() + line.status.len() + 24;
                if used > 65536 {
                    return Err(Error::Limit);
                }
                lines.push(line)
            }
            if page["next"].is_null() {
                break;
            }
            args["cursor"] = page["next"].clone();
        }
        Ok(lines)
    }

    pub(super) fn page(
        &self,
        state: &ReadView<'_>,
        issue: &str,
        ttl: Option<Option<u8>>,
    ) -> Result<(String, String)> {
        let r = read(state, "issue.get", json!({"issue":issue}))?;
        if r["life"] != "live" || self.value(state, &r, "life")? != "live" {
            return Err(Error::Denied);
        }
        let selected =
            |flag: bool, k: &str| flag.then(|| string(self.value(state, &r, k)?)).transpose();
        let fields = Fields {
            title: string(self.value(state, &r, "title")?)?,
            display_key: selected(self.display_key, "key")?,
            status: selected(self.status, "status")?,
            priority: selected(self.priority, "priority")?,
            description: selected(self.description, "body")?,
            labels: self
                .labels
                .then(|| {
                    serde_json::from_value(self.value(state, &r, "labels")?)
                        .map_err(|_| Error::Invalid)
                })
                .transpose()?,
            due: if self.due {
                let v = self.value(state, &r, "due")?;
                if v.is_null() { None } else { Some(string(v)?) }
            } else {
                None
            },
            plan: self.plan.then(|| self.lines(state, issue)).transpose()?,
        };
        let bytes = serde_json::to_string(&Document { fields, ttl }).map_err(|_| Error::Invalid)?;
        if bytes.len() > 65536 {
            return Err(Error::Limit);
        }
        Ok((bytes, string(r["revision"].clone())?))
    }
}
