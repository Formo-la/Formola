//! One private editor journal, independent of the workspace database and IPC.
use super::*;
use formola_core::{
    Incarnation, IssueId,
    draft::{Draft, MAX_CHECKPOINT},
};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

/// Hold one journal per editor session. Persist a prepared submission before
/// dispatch. Reopen this journal after a helper crash and reconcile its op.
pub struct DraftJournal {
    path: PathBuf,
    incarnation: Incarnation,
    issue: IssueId,
    _lease: File,
}

impl DraftJournal {
    /// The caller chooses a private local path distinct from the workspace,
    /// backups, exports and journals used by other editors.
    pub fn open(path: &Path, incarnation: Incarnation, issue: IssueId) -> Result<Self> {
        let lease = sql::lease(path, true, ".draft-lease")?;
        let path = sql::parent(path)
            .canonicalize()?
            .join(path.file_name().ok_or_else(Error::invalid)?);
        Ok(Self {
            path,
            incarnation,
            issue,
            _lease: lease,
        })
    }

    pub fn load(&self, now: u64) -> Result<Option<Draft>> {
        match sql::anchor(&self.path) {
            Ok(_) => {}
            Err(e) if e.code() == "absent" => return Ok(None),
            Err(e) => return Err(e),
        }
        const DIGEST: usize = 32;
        let mut data = Vec::new();
        File::open(&self.path)?
            .take((DIGEST + MAX_CHECKPOINT + 1) as u64)
            .read_to_end(&mut data)?;
        if data.len() > DIGEST + MAX_CHECKPOINT {
            return Err(Error::limit());
        }
        let Some((digest, bytes)) = data.split_at_checked(DIGEST) else {
            return Err(Error::storage());
        };
        if digest != Sha256::digest(bytes).as_slice() {
            return Err(Error::storage());
        }
        Ok(Some(Draft::restore(
            bytes,
            self.incarnation.clone(),
            self.issue.clone(),
            now,
        )?))
    }

    pub fn save(&self, draft: &Draft) -> Result<()> {
        if !draft.matches(&self.incarnation, &self.issue) {
            return Err(Error::stale());
        }
        // Never replace a damaged or unrelated file. The last confirmed
        // journal remains available after failure before the rename.
        let _ = self.load(0)?;
        let bytes = draft.checkpoint()?;
        let mut staged = tempfile::NamedTempFile::new_in(sql::parent(&self.path))?;
        staged.write_all(&Sha256::digest(&bytes))?;
        staged.write_all(&bytes)?;
        staged.as_file().sync_all()?;
        staged
            .persist(&self.path)
            .map_err(|e| Error::from(e.error))?;
        self.flush()
    }

    pub fn discard(&self) -> Result<()> {
        if self.load(0)?.is_some() {
            std::fs::remove_file(&self.path)?;
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&self) -> Result<()> {
        transfer::flush_dir(&self.path).map_err(|e| Error { unknown: true, ..e })
    }
}
