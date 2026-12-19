//! Private, per-incarnation recovery. Deliberately outside the authority DB,
//! grants, exports, backups, command history and replication.
use super::*;
use formola_core::draft::{self, Evidence};
use std::fs;
use std::io::{ErrorKind, Read, Write};

pub(super) fn directory(path: &Path, incarnation: &str) -> Result<PathBuf> {
    let directory = sql::parent(path).join(format!(".drafts-{incarnation}"));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(&directory) {
        Ok(()) => transfer::flush_dir(&directory)?,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    let meta = directory.symlink_metadata()?;
    if !meta.is_dir() {
        return Err(Error::denied());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & 0o077 != 0 || meta.uid() != path.metadata()?.uid() {
            return Err(Error::denied());
        }
    }
    Ok(directory)
}

pub(super) fn load(path: &Path) -> Result<Option<Vec<u8>>> {
    match sql::anchor(path) {
        Err(e) if e.code() == "absent" => return Ok(None),
        Err(e) => return Err(e),
        Ok(_) => {}
    }
    let mut data = Vec::new();
    File::open(path)?
        .take(draft::MAX_CHECKPOINT as u64 + 1)
        .read_to_end(&mut data)?;
    Ok(Some(data))
}

fn install(path: &Path, create: bool, bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() {
        fs::remove_file(path)?;
    } else {
        let dir = sql::parent(path);
        if create
            && fs::read_dir(dir)?
                .filter(|item| {
                    !item.as_ref().is_ok_and(|entry| {
                        entry
                            .file_name()
                            .to_str()
                            .is_some_and(|name| name.starts_with("group-"))
                    })
                })
                .take(draft::MAX_DRAFTS)
                .count()
                >= draft::MAX_DRAFTS
        {
            return Err(Error::limit());
        }
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        temp.write_all(bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(path).map_err(|e| Error::from(e.error))?;
    }
    transfer::flush_dir(path).map_err(|e| Error { unknown: true, ..e })
}

impl Workspace {
    /// Trusted local host only. A successful call confirms only the private
    /// recovery state. Submit the returned pending command separately, then
    /// acknowledge the actual durable workspace receipt.
    pub fn edit_draft(&mut self, request: &Value) -> Result<Value> {
        let issue = request["issue"]
            .as_str()
            .filter(|x| valid_id(x))
            .ok_or_else(Error::invalid)?;
        if request["incarnation"] != self.incarnation() {
            return Err(Error::stale());
        }
        let owner = self.read(|_, s| {
            Ok(
                json!({"workspace":s.workspace(),"incarnation":s.incarnation(),
                                           "person":s.person(),"device":s.device()}),
            )
        })?;
        let directory = directory(&self.path, self.incarnation())?;
        let _lock = sql::lease(&directory, true, ".lock")?;
        let path = directory.join(issue);
        let archive = directory.join(format!("group-{issue}"));
        let active = load(&path)?;
        let create = active.is_none();
        let previous = if create && (request["action"] == "input" || request["action"] == "history")
        {
            load(&archive)?
        } else {
            active
        };
        if request["action"] == "history" {
            return self.inspect_state(|state| {
                Ok(state.draft_history(&Context::local("", 0), request, previous.as_deref())?)
            });
        }
        let detail = if request["action"] == "input" && create {
            self.query("issue.get", &json!({"issue":issue}), &|| false)?
        } else {
            Value::Null
        };
        // Serialize the absence check with concurrent workspace writers.
        // Keep the reservation through the durable checkpoint replacement.
        // The transaction never mutates authority or advances its floor.
        let op = request["op"].as_str().filter(|x| valid_id(x));
        let reserved = if op.is_some() {
            self.check_file()?;
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            self.identity.check(&tx)?;
            pages::header(&tx)?;
            Some(tx)
        } else {
            None
        };
        let receipt = match (&reserved, op) {
            (Some(tx), Some(op)) => pages::lookup(tx, "receipt", op)?,
            _ => None,
        };
        let (view, update) = draft::transition(
            request,
            previous.as_deref(),
            &random(),
            Evidence {
                owner: &owner,
                issue: &detail,
                receipt: receipt.as_ref().map(|r| r.data.as_slice()),
            },
        )?;
        if let Some(bytes) = update {
            if request["action"] == "discard" {
                // Until the active file is unlinked it shadows the index. A
                // crash on either side always leaves the same witnessed ranges.
                if !bytes.is_empty() {
                    if archive.try_exists()? {
                        sql::anchor(&archive)?;
                    }
                    install(&archive, false, &bytes)?;
                }
                install(&path, false, &[])?;
            } else {
                install(&path, create, &bytes)?;
            }
        }
        Ok(view)
    }
}
