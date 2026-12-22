//! Trusted removal of a store this installation stops showing. Keep the normal
//! installation lease exclusive across preflight, the registration change and
//! content deletion.
use super::*;
use std::fs;

pub struct Removal {
    _lease: sql::Lease,
    path: PathBuf,
    anchor: Vec<u8>,
    directory: PathBuf,
    settled: Vec<PathBuf>,
}

/// One checked store while no other handle can use it.
struct Held {
    lease: sql::Lease,
    path: PathBuf,
    anchor: Vec<u8>,
    conn: Connection,
    identity: sql::Identity,
}

impl Held {
    /// Re-read the installation identity after excluding every other handle.
    fn take(path: &Path, workspace: &str) -> Result<Self> {
        if !valid_id(workspace) {
            return Err(Error::invalid());
        }
        let lease = sql::lease(path, true, ".lease")?;
        let anchor = sql::anchor(path)?;
        let path = path.canonicalize()?;
        let conn = sql::open(&path, true)?;
        let identity = sql::Identity::read(&conn, workspace, anchor.clone(), &path)?;
        Ok(Self {
            lease,
            path,
            anchor,
            conn,
            identity,
        })
    }

    /// Text somebody typed and never saved is nowhere else. Refuse to go on
    /// while any is left.
    fn drafts(&self) -> Result<(PathBuf, Vec<PathBuf>)> {
        let (workspace, incarnation) = (&self.identity.workspace, &self.identity.incarnation);
        let directory = draft::directory(&self.path, incarnation)?;
        let mut settled = vec![];
        let mut active = 0;
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_str().ok_or_else(Error::denied)?;
            let issue = if let Some(archived) = name.strip_prefix("group-") {
                archived
            } else {
                active += 1;
                if active > formola_core::draft::MAX_DRAFTS {
                    return Err(Error::limit());
                }
                name
            };
            if !valid_id(issue) {
                return Err(Error::denied());
            }
            let bytes = draft::load(&entry.path())?.ok_or_else(Error::stale)?;
            if !formola_core::draft::settled_draft(&bytes, workspace, incarnation, issue)? {
                return Err(Error::new("conflict"));
            }
            settled.push(entry.path());
        }
        Ok((directory, settled))
    }

    fn removal(self) -> Result<Removal> {
        let (directory, settled) = self.drafts()?;
        transfer::finish(self.conn)?;
        Ok(Removal {
            _lease: self.lease,
            path: self.path,
            anchor: self.anchor,
            directory,
            settled,
        })
    }
}

impl Workspace {
    /// A converted, shared or ordinary workspace is ineligible.
    pub fn prepare_sample_removal(
        path: &Path,
        workspace: &str,
        incarnation: &str,
        head: u64,
    ) -> Result<Removal> {
        if !valid_id(incarnation) {
            return Err(Error::invalid());
        }
        let mut held = Held::take(path, workspace)?;
        let tx = held
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        held.identity.check(&tx)?;
        let header = pages::header(&tx)?;
        if !header.is_sample()
            || !header.owner()
            || header.shared()
            || tx.prepare("SELECT 1 FROM sync_record")?.exists([])?
        {
            return Err(Error::denied());
        }
        if held.identity.incarnation != incarnation || header.head() != head {
            return Err(Error::stale());
        }
        sql::integrity(&tx)?;
        tx.commit()?;
        held.removal()
    }

    /// Continue a copy that cannot follow its group any more as a workspace of
    /// its own at `dest`, for the same person. Every local change comes along,
    /// sent or not. The group, its keys and its queue stay behind, so the old
    /// identity can be invited again. Finish the removal of the source only
    /// after registering the new store.
    pub fn separate(source: &Path, workspace: &str, dest: &Path) -> Result<(Self, Removal)> {
        let mut held = Held::take(source, workspace)?;
        held.drafts()?;
        let tx = held
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        held.identity.check(&tx)?;
        if !pages::header(&tx)?.shared() {
            return Err(Error::denied());
        }
        sql::integrity(&tx)?;
        let mut next = Self::carry(dest, &tx, true)?;
        tx.commit()?;
        next.verify()?;
        Ok((next, held.removal()?))
    }

    /// The store an interrupted [Self::separate] left behind. Only for one no
    /// registration has ever named, since nobody can have used it.
    pub fn discard(path: &Path) -> Result<()> {
        sql::anchor(path)?;
        let workspace: String = sql::open(path, false)?.query_row(
            "SELECT workspace FROM metadata WHERE id=1",
            [],
            |row| row.get(0),
        )?;
        Held::take(path, &workspace)?.removal()?.finish()
    }
}

impl Removal {
    /// Call only after the registry entry is durably retired. Never traverse
    /// an arbitrary subtree. The installation lock remains a stable inode.
    pub fn finish(self) -> Result<()> {
        if sql::anchor(&self.path)? != self.anchor {
            return Err(Error::denied());
        }
        for file in self.settled {
            fs::remove_file(file)?;
        }
        fs::remove_dir(&self.directory)?;
        transfer::flush_dir(&self.directory)?;
        fs::remove_file(&self.path)?;
        transfer::flush_dir(&self.path)?;
        let mut floor = self.path.into_os_string();
        floor.push(".floor");
        fs::remove_file(&floor)?;
        transfer::flush_dir(Path::new(&floor))
    }
}
