//! What one request may touch. The app names an installation and, for most
//! actions, exactly one identity inside it. Neither is ever guessed here.
use formola_core::valid_id;
use formola_store::Workspace;
use formola_sync::{Error, Result, normalize};
use serde::Deserialize;
use serde_json::Value;
use std::{
    fs::{File, Metadata},
    io::{ErrorKind, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const REGISTRY: u64 = 8 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    home: PathBuf,
    binding: String,
    /// Where a new connection goes. An enrolled workspace already pins its
    /// own address, so naming one again there is refused.
    #[serde(default)]
    pub server: Option<Server>,
    pub action: Action,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Server {
    Own(String),
    Hosted { accounts: String, relay: String },
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    // Nothing exists yet.
    Check,
    Apply {
        invitation: String,
        label: String,
        replace: bool,
    },
    PendingInvite,
    CancelInvite,
    Offer {
        person: Option<String>,
        name: String,
    },
    RefreshOffer,
    ReviewOffer,
    CloseOffer,
    RequestDevice {
        label: String,
        replace: bool,
    },
    Approve {
        request: String,
        person: Option<String>,
        name: String,
    },
    Read {
        invitation: String,
    },
    Join {
        slot: String,
        invitation: String,
        label: String,
    },
    Recover {
        slot: String,
    },
    // One workspace of this installation.
    Status,
    Enroll {
        label: String,
        #[serde(default)]
        team: bool,
        #[serde(default)]
        again: bool,
    },
    Activate,
    Sync {
        once: bool,
    },
    Pause {
        value: bool,
    },
    SignOut,
    Relink,
    Adopt {
        generation: u32,
    },
    ConfirmRecipients {
        generation: u32,
        head: u64,
    },
    Invite {
        #[serde(default)]
        person: Option<String>,
        name: String,
        #[serde(default)]
        recipient: Option<String>,
    },
    Remove {
        devices: Vec<String>,
        rotate: bool,
    },
    Finish,
    RotateKit,
    CheckKit,
    UpdateKit,
    Retire,
    // The account of this installation.
    SignIn,
    Account {
        /// Ask the service too. Otherwise only read what is kept here.
        ask: bool,
    },
    RevokeSession {
        id: String,
    },
    EndSession,
    CloseAccount,
}

pub fn private(path: &Path, uid: u32, directory: bool) -> Result<Metadata> {
    let meta = path.symlink_metadata().map_err(|_| Error::Storage)?;
    if meta.uid() != uid
        || meta.mode() & 0o077 != 0
        || if directory {
            !meta.is_dir()
        } else {
            !meta.is_file() || meta.nlink() != 1
        }
    {
        return Err(Error::Continuity);
    }
    Ok(meta)
}

impl Request {
    fn directory(&self) -> Result<(u32, &str)> {
        if !self.home.is_absolute()
            || self
                .home
                .canonicalize()
                .map_err(|_| Error::Storage)?
                .as_os_str()
                != self.home.as_os_str()
        {
            return Err(Error::Invalid);
        }
        let meta = self.home.symlink_metadata().map_err(|_| Error::Storage)?;
        let uid = meta.uid();
        let meta = private(&self.home, uid, true)?;
        let prefix = format!("formola.custody.v1/{uid}/{}/{}/", meta.dev(), meta.ino());
        let suffix = self
            .binding
            .strip_prefix(&prefix)
            .ok_or(Error::Continuity)?;
        Ok((uid, suffix))
    }
    /// A run that belongs to the installation rather than to one workspace.
    pub fn only(&self, scope: &str) -> Result<()> {
        if self.directory()?.1 == scope {
            Ok(())
        } else {
            Err(Error::Continuity)
        }
    }
    /// The unused slot the app chose for a workspace that comes from elsewhere.
    /// Its store cannot move later. The app registers it after this run.
    pub fn vacant(&self, scope: &str, slot: &str) -> Result<PathBuf> {
        self.only(scope)?;
        if !valid_id(slot) {
            return Err(Error::Invalid);
        }
        let path = self.home.join(format!("{slot}.sqlite"));
        match path.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(path),
            Err(_) => Err(Error::Storage),
            Ok(_) => Err(Error::Conflict),
        }
    }
    /// The person's own server, exactly as they reviewed it.
    pub fn own(&self) -> Result<Option<&str>> {
        match &self.server {
            Some(Server::Own(origin)) if normalize(origin)? == *origin => Ok(Some(origin)),
            None => Ok(None),
            _ => Err(Error::Invalid),
        }
    }

    // Accept the CLI's own compact, unique-key manifest only. Neither a
    // caller-selected database path nor a stale incarnation may pick a slot.
    pub fn workspace(&self) -> Result<Workspace> {
        let (uid, suffix) = self.directory()?;
        let ids = suffix.split('/').collect::<Vec<_>>();
        let [workspace, incarnation, person, device] = ids[..] else {
            return Err(Error::Continuity);
        };
        if !ids.iter().all(|s| valid_id(s)) {
            return Err(Error::Continuity);
        }
        let path = self.home.join("registry.json");
        private(&path, uid, false)?;
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|f| f.take(REGISTRY + 1).read_to_end(&mut bytes))
            .map_err(|_| Error::Storage)?;
        if bytes.len() as u64 > REGISTRY {
            return Err(Error::Limit);
        }
        let doc: Value = serde_json::from_slice(&bytes).map_err(|_| Error::Storage)?;
        let stores = doc["stores"].as_object().ok_or(Error::Storage)?;
        if serde_json::to_vec(&doc).map_err(|_| Error::Storage)? != bytes
            || !doc["generation"].as_str().is_some_and(valid_id)
            || doc
                .get("default")
                .is_some_and(|d| !d.as_str().is_some_and(|id| stores.contains_key(id)))
            || doc.as_object().is_none_or(|o| {
                o.keys()
                    .any(|k| !matches!(k.as_str(), "generation" | "default" | "stores"))
            })
            || stores
                .iter()
                .any(|(k, v)| !valid_id(k) || !v.as_str().is_some_and(valid_id))
        {
            return Err(Error::Storage);
        }
        let slot = doc["stores"][workspace].as_str().ok_or(Error::Continuity)?;
        let path = self.home.join(format!("{slot}.sqlite"));
        private(&path, uid, false)?;
        let w = Workspace::open(&path, workspace)?;
        if (w.incarnation(), w.person(), w.device()) != (incarnation, person, device) {
            return Err(Error::Continuity);
        }
        Ok(w)
    }
}
