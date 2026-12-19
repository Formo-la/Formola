//! Trusted synthetic workspace removal. Keep the normal installation lease
//! exclusive across preflight, registration removal and content deletion.
use super::*;
use std::fs;

pub struct SampleRemoval {
    _lease: sql::Lease,
    path: PathBuf,
    anchor: Vec<u8>,
    directory: PathBuf,
    settled: Vec<PathBuf>,
}

impl Workspace {
    /// Re-read installation identity and sample state after excluding every
    /// other handle. A converted, shared or ordinary workspace is ineligible.
    pub fn prepare_sample_removal(
        path: &Path,
        workspace: &str,
        incarnation: &str,
        head: u64,
    ) -> Result<SampleRemoval> {
        if !valid_id(workspace) || !valid_id(incarnation) {
            return Err(Error::invalid());
        }
        let lease = sql::lease(path, true, ".lease")?;
        let anchor = sql::anchor(path)?;
        let path = path.canonicalize()?;
        let mut conn = sql::open(&path, true)?;
        let identity = sql::Identity::read(&conn, workspace, anchor.clone(), &path)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        identity.check(&tx)?;
        let header = pages::header(&tx)?;
        if !header.is_sample()
            || !header.owner()
            || header.shared()
            || tx.prepare("SELECT 1 FROM sync_record")?.exists([])?
        {
            return Err(Error::denied());
        }
        if identity.incarnation != incarnation || header.head() != head {
            return Err(Error::stale());
        }
        sql::integrity(&tx)?;
        tx.commit()?;
        transfer::finish(conn)?;
        let directory = draft::directory(&path, incarnation)?;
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
        Ok(SampleRemoval {
            _lease: lease,
            path,
            anchor,
            directory,
            settled,
        })
    }
}

impl SampleRemoval {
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
