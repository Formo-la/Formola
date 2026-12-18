//! Installation-local evidence independent of the SQLite file. This detects a
//! replaced file and an older in-place snapshot. It cannot detect restoration
//! of the entire installation or a hostile process with this user's privileges.
use super::*;
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, Write};
use std::time::Instant;

pub(super) struct Floor {
    path: PathBuf,
    tag: Vec<u8>,
}

impl Floor {
    pub(super) fn new(path: &Path, anchor: &[u8], workspace: &str, incarnation: &str) -> Self {
        let mut name = path.as_os_str().to_owned();
        name.push(".floor");
        let mut hash = Sha256::new();
        hash.update(b"formola-floor-1");
        hash.update(anchor);
        hash.update(workspace);
        hash.update(incarnation);
        Self {
            path: PathBuf::from(name),
            tag: hash.finalize().to_vec(),
        }
    }

    fn record(&self, n: u64) -> Vec<u8> {
        let mut bytes = n.to_be_bytes().to_vec();
        let mut hash = Sha256::new();
        hash.update(&self.tag);
        hash.update(&bytes);
        bytes.extend_from_slice(&hash.finalize());
        bytes
    }

    pub(super) fn create(&self, generation: u64) -> Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(sql::parent(&self.path))?;
        tmp.write_all(&self.record(generation))?;
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(&self.path)
            .map_err(|e| Error::from(e.error))?;
        transfer::flush_dir(&self.path)
    }

    fn read(&self, writer: bool) -> Result<(File, u64)> {
        let meta = fs::symlink_metadata(&self.path).map_err(|_| Error::denied())?;
        if !meta.is_file() || meta.len() != 40 {
            return Err(Error::denied());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() != 1 || meta.mode() & 0o077 != 0 {
                return Err(Error::denied());
            }
        }
        let mut file = OpenOptions::new()
            .read(true)
            .write(writer)
            .open(&self.path)?;
        let start = Instant::now();
        loop {
            let acquired = if writer {
                file.try_lock()
            } else {
                file.try_lock_shared()
            };
            match acquired {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock)
                    if start.elapsed() < Duration::from_millis(250) =>
                {
                    std::thread::sleep(Duration::from_millis(1))
                }
                Err(std::fs::TryLockError::WouldBlock) => return Err(Error::new("busy")),
                Err(_) => return Err(Error::storage()),
            }
        }
        let mut bytes = [0u8; 40];
        file.read_exact(&mut bytes)?;
        let n = u64::from_be_bytes(bytes[..8].try_into().map_err(|_| Error::storage())?);
        if self.record(n) != bytes {
            return Err(Error::denied());
        }
        Ok((file, n))
    }

    pub(super) fn minimum(&self) -> Result<u64> {
        Ok(self.read(false)?.1)
    }

    /// Advance after SQLite commit, before exposing success. A crash may leave a
    /// newer durable generation. A torn marker fails closed. Never move backward
    /// if another writer has already accepted the next operation.
    pub(super) fn publish(&self, generation: u64) -> Result<()> {
        let result = || -> Result<()> {
            let (mut file, previous) = self.read(true)?;
            if previous < generation {
                file.rewind()?;
                file.write_all(&self.record(generation))?;
                file.sync_data()?;
            }
            Ok(())
        };
        result().map_err(|_| Error {
            code: "storage",
            unknown: true,
            damaged: false,
        })
    }
}
