//! Private, per-incarnation recovery. Deliberately outside the authority DB,
//! grants, exports, backups, command history and replication.
use super::*;
use formola_core::draft::{self, Evidence};
use std::fs;
use std::io::{ErrorKind, Read, Write};

const PREVIOUS_CHANGE: &str = "SELECT * FROM records WHERE kind='history' AND json_extract(CAST(payload AS TEXT),'$.issue')=? AND id<? ORDER BY id DESC LIMIT 1";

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

pub(super) fn install(path: &Path, create: bool, bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() {
        fs::remove_file(path)?;
    } else {
        let dir = sql::parent(path);
        if create
            && fs::read_dir(dir)?
                .filter(|item| {
                    // Each active entry has the name of its issue.
                    !item.as_ref().is_ok_and(|entry| {
                        entry
                            .file_name()
                            .to_str()
                            .is_some_and(|name| !valid_id(name))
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

/// Remove a finished entry and keep its index. Until the active file is
/// unlinked it shadows the index. A crash on either side always leaves the same
/// witnessed ranges.
fn retire(directory: &Path, issue: &str, ranges: &[u8]) -> Result<()> {
    if !ranges.is_empty() {
        let archive = directory.join(format!("group-{issue}"));
        if archive.try_exists()? {
            sql::anchor(&archive)?;
        }
        install(&archive, false, ranges)?;
    }
    install(&directory.join(issue), false, &[])
}

/// Whoever leaves an issue without discarding its finished entry leaves the
/// entry here. A full folder lets go of these, and of nothing that anybody
/// still has to save.
fn make_room(scope: &DraftScope) -> Result<bool> {
    let mut made = false;
    for (issue, data) in scope.entries()? {
        if let Ok(Some(index)) = draft::finished(&data, &scope.owner, &issue) {
            retire(&scope.directory, &issue, &index)?;
            made = true;
        }
    }
    Ok(made)
}

/// A confirmed local write and the independent outcome of acknowledging
/// it in private recovery. An acknowledgment error cannot undo the write.
/// Reread the checkpoint and reconcile by op before sending another edit.
pub struct DraftCommit {
    pub receipt: Value,
    pub recovery: Result<Value>,
}

// The view can contain private, unsubmitted text.
impl std::fmt::Debug for DraftCommit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DraftCommit")
            .field("acknowledged", &self.recovery.is_ok())
            .finish_non_exhaustive()
    }
}

pub(super) struct DraftScope {
    pub(super) owner: Value,
    pub(super) directory: PathBuf,
    _lease: sql::Lease,
}

impl DraftScope {
    /// Every active entry by its issue, in one order. An entry that can't be
    /// read stays where it is.
    fn entries(&self) -> Result<Vec<(String, Vec<u8>)>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(&self.directory)? {
            let name = entry?.file_name();
            let Some(issue) = name.to_str().filter(|name| valid_id(name)) else {
                continue;
            };
            if let Ok(Some(data)) = load(&self.directory.join(issue)) {
                found.push((issue.to_owned(), data));
            }
        }
        found.sort();
        Ok(found)
    }

    /// Text that was typed into an issue which is gone for good by now. No
    /// window shows it any more.
    pub(super) fn stranded(&self, db: &Connection) -> Result<Vec<Value>> {
        let mut found = Vec::new();
        for (issue, data) in self.entries()? {
            if let Some(marker) = pages::lookup(db, "retired", &issue)?
                && let Ok(texts) = draft::stranded(&data, &self.owner, &marker)
            {
                found.extend(texts);
            }
        }
        Ok(found)
    }

    pub(super) fn discard(&self, issue: &str) -> Result<()> {
        retire(&self.directory, issue, &[])
    }
}

impl Workspace {
    /// Dispatch the exact stored command, including after a lost response.
    /// The checked generation and operation must both match. A failure
    /// leaves the submission pending, even on cancellation. The private lease
    /// lasts from the first check to the receipt. So whoever gets it next and
    /// finds no receipt knows that this save never happened, and once it is
    /// settled it never can.
    pub fn commit_pending(
        &mut self,
        issue: &formola_core::IssueId,
        generation: &str,
        op: &formola_core::OperationId,
        cancel: &dyn Fn() -> bool,
    ) -> Result<DraftCommit> {
        check_cancel(cancel)?;
        if !valid_id(generation) {
            return Err(Error::invalid());
        }
        let scope = self.draft_scope()?;
        let issue = issue.as_str();
        let mut request =
            json!({"v":1,"issue":issue,"incarnation":self.incarnation(),"action":"read"});
        let view = self.locked_draft(&scope, issue, &request)?;
        if view["generation"] != generation {
            return Err(Error::stale());
        }
        let pending = &view["draft"]["pending"];
        if pending["op"] != op.as_str() {
            return Err(Error::stale());
        }
        // Keep the private lease across the authority transaction. Concurrent
        // rejection or discard cannot invalidate this checked submission.
        let receipt = self.execute("issue.update", pending, cancel)?;
        request["action"] = json!("acknowledge");
        request["op"] = json!(op.as_str());
        request["generation"] = json!(generation);
        let recovery = self.locked_draft(&scope, issue, &request);
        Ok(DraftCommit { receipt, recovery })
    }

    /// Trusted local host only. A successful call confirms only the private
    /// recovery state. Submit the returned pending command separately, then
    /// acknowledge the actual durable workspace receipt. After a lost answer
    /// `settle` does whichever of acknowledge and rejected is true, which only
    /// a store that keeps its drafts' lease for the length of a save can know.
    /// Use `resume` to open and settle the current entry in one call.
    pub fn edit_draft(&mut self, request: &Value) -> Result<Value> {
        let issue = request["issue"]
            .as_str()
            .filter(|x| valid_id(x))
            .ok_or_else(Error::invalid)?;
        if request["incarnation"] != self.incarnation() {
            return Err(Error::stale());
        }
        let scope = self.draft_scope()?;
        if request["action"] != "settle" {
            return self.locked_draft(&scope, issue, request);
        }
        let mut answer = request.clone();
        answer["action"] = json!("acknowledge");
        match self.locked_draft(&scope, issue, &answer) {
            Err(e) if e.code() == "absent" => {
                answer["action"] = json!("rejected");
                self.locked_draft(&scope, issue, &answer)
            }
            settled => settled,
        }
    }

    pub(super) fn draft_scope(&self) -> Result<DraftScope> {
        let owner = self.read(|_, s| {
            Ok(
                json!({"workspace":s.workspace(),"incarnation":s.incarnation(),
                      "person":s.person(),"device":s.device()}),
            )
        })?;
        let directory = directory(&self.path, self.incarnation())?;
        let lease = sql::short_lease(&directory, ".lock")?;
        Ok(DraftScope {
            owner,
            directory,
            _lease: lease,
        })
    }

    fn locked_draft(&mut self, scope: &DraftScope, issue: &str, request: &Value) -> Result<Value> {
        let directory = &scope.directory;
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
            let (result, name) = self.read(|db, h| {
                let mut rows = pages::base(db)?;
                if let Some(row) = pages::lookup(db, "issue", issue)? {
                    rows.push(row);
                }
                let s = formola_core::Segment::read(rows).map_err(|_| Error::storage())?;
                // The issue_history index supports seek and rewind. Read at
                // most 101 visible entries plus their actual group proofs.
                let mut stmt = db.prepare_cached(PREVIOUS_CHANGE)?;
                let mut previous_row = |before: usize| -> Result<Option<formola_core::StorageRow>> {
                    let mut cursor = stmt.query(params![issue, format!("{before:020}")])?;
                    cursor.next()?.map(pages::record).transpose()
                };
                let failure = std::cell::Cell::new(None);
                let failed = |error| {
                    failure.set(Some(error));
                    formola_core::Error::storage_error()
                };
                let result = s
                    .draft_history(
                        &Context::local("", 0),
                        request,
                        previous.as_deref(),
                        |before| previous_row(before).map_err(failed),
                        |op| pages::lookup(db, "event", op).map_err(failed),
                    )
                    .map_err(|e| failure.get().unwrap_or_else(|| Error::from(e)))?;
                Ok((result, h.name().to_owned()))
            })?;
            self.name = name;
            return Ok(result);
        }
        // Serialize the look at the issue and operation reconciliation
        // with workspace writers through durable checkpoint replacement.
        // The reservation never mutates authority or advances its floor.
        let resume = request["action"] == "resume";
        if resume {
            if request["v"] != 1 {
                return Err(Error::incompatible());
            }
            if request.as_object().is_none_or(|fields| fields.len() != 4) {
                return Err(Error::invalid());
            }
        }
        let read = request["action"] == "read" || resume;
        let looks = !read && draft::needs_issue(request);
        let op = request["op"].as_str().filter(|x| valid_id(x));
        let mut detail = Value::Null;
        let about = json!({"issue":issue});
        if read && previous.is_some() {
            // Typed text can be read whatever happened to the rest.
            detail = self
                .query("issue.get", &about, &|| false)
                .unwrap_or_default();
        }
        if resume {
            let Some(bytes) = previous else {
                return Ok(json!({"generation":null,"draft":null}));
            };
            // An ordinary open takes no write reservation. Only a pending save
            // needs the receipt snapshot pinned through replacement.
            let mut reservation = None;
            let (view, update) = draft::resume(
                &bytes,
                &scope.owner,
                issue,
                &detail,
                &random(),
                |operation| -> Result<_> {
                    self.check_file()?;
                    let tx = self
                        .conn
                        .transaction_with_behavior(TransactionBehavior::Immediate)?;
                    self.identity.check(&tx)?;
                    pages::header(&tx)?;
                    let row = pages::lookup(&tx, "receipt", operation)?;
                    reservation = Some(tx);
                    Ok(row.map(|row| row.data))
                },
            )?;
            if let Some(bytes) = update {
                install(&path, false, &bytes)?;
            }
            return Ok(view);
        }
        let reserved = if looks || op.is_some() {
            self.check_file()?;
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            self.identity.check(&tx)?;
            let header = pages::header(&tx)?;
            if looks {
                let now = pages::query(
                    &tx,
                    &header,
                    &Context::local("", 0),
                    "issue.get",
                    &about,
                    &|| false,
                    &self.seek,
                );
                detail = match now {
                    // An entry knows more about its issue than what remains.
                    Err(e) if e.code() == "absent" && !create => Value::Null,
                    Err(e) if e.code() == "absent" => {
                        let marker = pages::lookup(&tx, "retired", issue)?;
                        let left = marker.as_ref().map(draft::remains);
                        left.transpose()?.unwrap_or_default()
                    }
                    now => now?,
                };
                self.name = header.name().to_owned();
            }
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
                owner: &scope.owner,
                issue: &detail,
                receipt: receipt.as_ref().map(|r| r.data.as_slice()),
            },
        )?;
        if let Some(bytes) = update {
            if request["action"] == "discard" {
                retire(directory, issue, &bytes)?;
            } else {
                match install(&path, create, &bytes) {
                    Err(e) if e.code() == "limit" && make_room(scope)? => {
                        install(&path, create, &bytes)?;
                    }
                    done => done?,
                }
            }
        }
        Ok(view)
    }
}

#[cfg(test)]
#[test]
fn history_cursor_seeks_by_issue_and_absolute_position() {
    let dir = tempfile::tempdir().unwrap();
    let db = Workspace::create(&dir.path().join("scoped.db"), "Scoped").unwrap();
    let mut explain = db
        .conn
        .prepare(&format!("EXPLAIN QUERY PLAN {PREVIOUS_CHANGE}"))
        .unwrap();
    let plan = explain
        .query_map(params![random(), "00000000000000010000"], |r| {
            r.get::<_, String>(3)
        })
        .unwrap()
        .collect::<std::result::Result<Vec<_>, _>>()
        .unwrap();
    assert!(
        plan.iter().any(|step| step.contains("SEARCH")
            && step.contains("issue_history")
            && step.contains("id<?")),
        "{plan:?}"
    );
    assert!(
        plan.iter()
            .all(|step| !step.contains("SCAN") && !step.contains("TEMP B-TREE")),
        "{plan:?}"
    );
}
