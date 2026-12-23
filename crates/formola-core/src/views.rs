//! Saved definitions are bounded preferences. Issue rows never enter a catalog.
use super::*;

fn preset(name: &str) -> Result<Value> {
    let open = &STATUS[..4];
    Ok(match name {
        "all" => json!({"name":"All","query":{"where":{"status":open}}}),
        "mine" => {
            json!({"name":"Mine","query":{"where":{"all":[{"status":open},{"assignee":["me"]}]}}})
        }
        "urgent" => {
            json!({"name":"Urgent","query":{"where":{"all":[{"status":open},{"priority":["urgent"]}]}}})
        }
        _ => return Err(INVALID),
    })
}

fn size(value: &Value, limit: usize) -> Result<()> {
    if serde_json::to_vec(value).map_err(|_| INVALID)?.len() > limit {
        return Err(LIMIT);
    }
    Ok(())
}

fn definition(v: &Value) -> Result<()> {
    closed(v, "name query presentation")?;
    title(text(v, "name")?, 80)?;
    query::compile(&v["query"], "me", false)?;
    if let Some(p) = v.get("presentation") {
        closed(p, "layout density properties")?;
        read::option(p, "layout", "list", &["list", "board"])?;
        read::option(
            p,
            "density",
            "standard",
            &["compact", "standard", "comfortable"],
        )?;
        if let Some(fields) = p.get("properties") {
            let fields = fields.as_array().ok_or(INVALID)?;
            check(fields.len() <= 8)?;
            for (i, f) in fields.iter().enumerate() {
                check(
                    matches!(
                        f.as_str(),
                        Some(
                            "key"
                                | "status"
                                | "priority"
                                | "assignee"
                                | "cycle"
                                | "due"
                                | "labels"
                                | "parent"
                        )
                    ) && !fields[..i].contains(f),
                )?;
            }
        }
    }
    size(v, 4096)
}

pub(super) fn catalog(map: &Value) -> Result<()> {
    let items = map.as_object().ok_or(INVALID)?;
    if items.len() > 32 {
        return Err(LIMIT);
    }
    for (key, value) in items {
        check(valid_id(key))?;
        definition(value)?;
    }
    size(map, 16384)
}

impl State {
    pub(super) fn check_personal(&self) -> Result<()> {
        let Some(v) = &self.personal else {
            return Ok(());
        };
        closed(v, "person device revision views")?;
        check(v["person"] == self.person && v["device"] == self.device)?;
        id(v, "revision")?;
        catalog(&v["views"])
    }

    fn personal_revision(&self) -> &str {
        self.personal
            .as_ref()
            .and_then(|v| v["revision"].as_str())
            .unwrap_or(&self.incarnation)
    }

    fn views(&self, scope: &str) -> Result<&Value> {
        match scope {
            "personal" => Ok(self.personal.as_ref().map_or(&Value::Null, |v| &v["views"])),
            "shared" => Ok(self.settings.value("views")),
            _ => Err(INVALID),
        }
    }

    pub(super) fn catalog_list(&self, c: &Context, p: &Value) -> Result<Value> {
        closed(p, "")?;
        let mut list = json!({"personalRevision":self.personal_revision(),"sharedRevision":self.settings.revision,
        "canShare":!c.read_only && self.is_owner(),"builtin":{}});
        for key in ["all", "mine", "urgent"] {
            list["builtin"][key] = preset(key)?;
        }
        for scope in ["personal", "shared"] {
            let map = self.views(scope)?;
            list[scope] = if map.is_null() {
                json!({})
            } else {
                map.clone()
            };
        }
        Ok(list)
    }

    pub(super) fn resolve_query(&self, value: &Value, suggest: bool) -> Result<query::Plan> {
        let Some(reference) = value.as_str() else {
            return query::compile(value, &self.person, suggest);
        };
        if let Some((scope, key)) = reference.split_once('/') {
            check(valid_id(key))?;
            let v = self.views(scope)?.get(key).ok_or(ABSENT)?;
            query::compile(&v["query"], &self.person, suggest)
        } else {
            query::compile(&preset(reference)?["query"], &self.person, false)
        }
    }

    pub(super) fn put_view(
        &mut self,
        c: &Context,
        p: &Value,
        mut event: DomainEvent,
    ) -> Result<serde_json::Map<String, Value>> {
        closed(p, "scope id definition op incarnation expected")?;
        let scope = text(p, "scope")?;
        let key = id(p, "id")?;
        let mut map = self.views(scope)?.clone();
        let shared = scope == "shared";
        if shared && !self.is_owner() {
            return Err(DENIED);
        }
        let expected = if shared {
            &self.settings.revision
        } else {
            self.personal_revision()
        };
        if id(p, "expected")? != expected {
            return Err(STALE);
        }
        check(c.revision != expected)?;
        if map.is_null() {
            map = json!({})
        }
        let value = p.get("definition").ok_or(INVALID)?;
        if value.is_null() {
            map.as_object_mut()
                .ok_or(INVALID)?
                .remove(key)
                .ok_or(ABSENT)?;
        } else {
            check(&map[key] != value)?;
            map[key] = value.clone();
        }
        if shared {
            // The wire intent has its own fingerprint. Only the owner settings
            // event crosses the existing authenticated replication boundary.
            let update = json!({"expected":expected,"patch":{"views":map}});
            event.method = "workspace.update".into();
            event.changes = Box::new([self.update_settings(&update, &event.method)?]);
            return self.reduce(c, event);
        }
        catalog(&map)?;
        let next = self
            .head
            .checked_add(1)
            .filter(|s| *s <= i64::MAX as u64)
            .ok_or(LIMIT)?;
        let Value::Object(receipt) = json!({"op":event.op,"revision":c.revision,"sequence":next.to_string(),"changed":["personalViews"]})
        else {
            return Err(INVALID);
        };
        self.head = next;
        self.dirty.clear();
        self.personal = Some(
            json!({"person":self.person,"device":self.device,"revision":c.revision,"views":map}),
        );
        Ok(receipt)
    }
}
