//! Workspaces that leave this installation's list. The registry replacement is
//! the visibility boundary. A tiny private intent file permits an explicit
//! retry after a crash between that and unlinking the checked content. Never
//! delete anything on open.
use super::*;

const MAX_INTENT: usize = 1024;

impl Registry {
    fn intent(&self, marker: &Path) -> Result<Option<Value>> {
        if !marker.try_exists()? {
            return Ok(None);
        }
        owned(marker, false)?;
        let mut contents = Vec::new();
        File::open(marker)?
            .take(MAX_INTENT as u64 + 1)
            .read_to_end(&mut contents)?;
        Ok(Some(wire::document(&contents, MAX_INTENT)?))
    }
    fn declare(&self, marker: &Path, intent: &Value) -> Result<()> {
        if marker.try_exists()? {
            owned(marker, false)?;
        }
        let mut file = NamedTempFile::new_in(&self.0)?;
        file.write_all(intent.to_string().as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(marker).map_err(|e| e.error)?;
        self.settle()
    }
    fn settle(&self) -> Result<()> {
        #[cfg(unix)]
        File::open(&self.0)?.sync_all()?;
        Ok(())
    }
    /// The content goes last. Whatever fails here, asking again finishes it.
    fn erase(&self, removal: Option<Removal>, marker: &Path) -> Result<()> {
        let finish = || -> Result<()> {
            if let Some(guard) = removal {
                guard.finish()?;
            }
            fs::remove_file(marker)?;
            self.settle()
        };
        finish().map_err(|e| Fault { unknown: true, ..e })
    }

    pub fn remove_sample(&self, id: &str, input: &Value) -> Result<Value> {
        if !formola_core::valid_id(id) || input.as_object().is_none_or(|o| o.len() != 2) {
            return Err(invalid());
        }
        let incarnation = input["incarnation"]
            .as_str()
            .filter(|s| formola_core::valid_id(s))
            .ok_or_else(invalid)?;
        let head = input["head"].as_str().ok_or_else(invalid)?;
        let number = head.parse::<u64>().map_err(|_| invalid())?;
        if number.to_string() != head {
            return Err(invalid());
        }
        let _setup = self.lock()?;
        let mut manifest = self.manifest()?;
        let marker = self.0.join(format!(".retire-{id}"));
        let stores = manifest["stores"].as_object().ok_or_else(invalid)?;
        let current = stores.get(id).and_then(Value::as_str);
        let slot = match current {
            Some(slot) => slot.to_owned(),
            None => {
                let intent = self.intent(&marker)?.ok_or(Fault::new("absent"))?;
                if intent["workspace"] != id || intent["confirmed"] != *input {
                    return Err(Fault::new("stale"));
                }
                named(&intent["slot"])?.to_owned()
            }
        };
        if stores.iter().any(|(key, s)| key != id && s == &slot) {
            return Err(Fault::new("denied"));
        }
        let path = self.slot(&slot);
        let removal = if current.is_some() || path.try_exists()? {
            owned(&path, false)?;
            Some(Workspace::prepare_sample_removal(
                &path,
                id,
                incarnation,
                number,
            )?)
        } else {
            None
        };
        if current.is_some() {
            let record = json!({"workspace":id,"slot":slot,"confirmed":input});
            self.declare(&marker, &record)?;
            manifest["stores"]
                .as_object_mut()
                .ok_or_else(invalid)?
                .remove(id);
            if manifest["default"] == id {
                manifest
                    .as_object_mut()
                    .ok_or_else(invalid)?
                    .remove("default");
            }
            self.save(manifest)?;
        }
        self.erase(removal, &marker)?;
        Ok(json!({"workspace":id,"completed":true}))
    }

    /// Keep a copy that cannot follow its group any more as a workspace of its
    /// own, in the same place of the list. Its old identity becomes free, so
    /// this installation can be invited to that workspace again. Asking again
    /// finishes an interrupted attempt and answers the same.
    pub fn separate(&self, id: &str) -> Result<Value> {
        if !formola_core::valid_id(id) {
            return Err(invalid());
        }
        let _setup = self.lock()?;
        let mut manifest = self.manifest()?;
        let marker = self.0.join(format!(".separate-{id}"));
        let earlier = self.intent(&marker)?;
        if earlier.as_ref().is_some_and(|i| i["workspace"] != id) {
            return Err(Fault::new("storage"));
        }
        let stores = manifest["stores"].as_object().ok_or_else(invalid)?;
        let registered = |slot: &str| stores.iter().find(|(_, s)| *s == slot);
        let current = stores.get(id).and_then(Value::as_str);
        if let Some(intent) = &earlier {
            let (old, next) = (named(&intent["slot"])?, named(&intent["next"])?);
            // An attempt that never reached the list left a copy nobody has
            // seen. After one that did, only the old content may remain.
            let finished = current != Some(old);
            let leftover = if finished { old } else { next };
            if registered(leftover).is_some() {
                return Err(Fault::new("denied"));
            }
            let kept = if current.is_none() {
                let (kept, _) = registered(next).ok_or(Fault::new("storage"))?;
                Some(summary(&self.registered(&manifest, kept)?))
            } else {
                None
            };
            let path = self.slot(leftover);
            if path.try_exists()? {
                owned(&path, false)?;
                Workspace::discard(&path).map_err(|e| Fault {
                    unknown: finished,
                    ..e.into()
                })?;
            }
            if finished {
                self.erase(None, &marker)?;
            }
            // Unless an invitation has brought this workspace back since.
            if let Some(kept) = kept {
                return Ok(kept);
            }
        }
        let old = current.ok_or(Fault::new("absent"))?.to_owned();
        let next = new_id();
        self.declare(&marker, &json!({"workspace":id,"slot":old,"next":next}))?;
        let place = self.slot(&next);
        let (store, removal) = Workspace::separate(&self.path(&manifest, id)?, id, &place)
            .inspect_err(|_| {
                // Nothing was built, so no later call has anything to find.
                if place.try_exists().is_ok_and(|built| !built) {
                    let _ = fs::remove_file(&marker);
                }
            })?;
        let kept = summary(&store);
        let stores = manifest["stores"].as_object_mut().ok_or_else(invalid)?;
        stores.remove(id);
        stores.insert(store.workspace().into(), next.into());
        if manifest["default"] == id {
            manifest["default"] = store.workspace().into();
        }
        self.save(manifest)?;
        self.erase(Some(removal), &marker)?;
        Ok(kept)
    }
}

fn named(slot: &Value) -> Result<&str> {
    slot.as_str()
        .filter(|s| formola_core::valid_id(s))
        .ok_or_else(invalid)
}
