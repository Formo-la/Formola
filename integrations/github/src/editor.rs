//! Local F-06 handoff. No provider, credential, branch, command string or
//! delegated intent enters this API. Only the installed controller calls it.
use super::{Binding, Connection, Error, OptionalExtension, Result, Workspace, private_ledger};
use rusqlite::params;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs::{File, Metadata},
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
use zeroize::Zeroizing;

/// Only native installed programs. No PATH lookup, shell scripts or custom flags.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    Code,
    Codium,
    #[cfg(test)]
    Probe,
}

impl Editor {
    fn executable(self) -> &'static Path {
        Path::new(match self {
            #[cfg(target_os = "linux")]
            Self::Code => "/usr/share/code/code",
            #[cfg(target_os = "linux")]
            Self::Codium => "/usr/share/codium/codium",
            #[cfg(target_os = "macos")]
            Self::Code => "/Applications/Visual Studio Code.app/Contents/MacOS/Electron",
            #[cfg(target_os = "macos")]
            Self::Codium => "/Applications/VSCodium.app/Contents/MacOS/Electron",
            #[cfg(test)]
            Self::Probe => "/usr/bin/true",
        })
    }

    fn installed(path: &str) -> Result<Self> {
        [
            Self::Code,
            Self::Codium,
            #[cfg(test)]
            Self::Probe,
        ]
        .into_iter()
        .find(|choice| choice.executable().as_os_str() == path)
        .ok_or(Error::Denied)
    }
}

/// The trusted host presents both paths and the verified repository identity.
/// Review is synchronous, independently required on every launch and never persisted.
pub struct Review<'a> {
    pub binding: &'a Binding,
    pub folder: &'a Path,
    pub executable: &'a Path,
    pub sha256: &'a str,
}

fn owned(path: &Path, folder: bool) -> Result<Metadata> {
    let m = path.symlink_metadata().map_err(|_| Error::Unavailable)?;
    if m.uid() != rustix::process::geteuid().as_raw()
        || m.mode() & 0o022 != 0
        || if folder {
            !m.is_dir()
        } else {
            !m.is_file() || m.nlink() != 1
        }
    {
        return Err(Error::Denied);
    }
    Ok(m)
}

// Let Git parse only the explicitly opened file as data. Never discover a
// repository, run its configured helpers, resolve an include or contact a remote.
fn origin(folder: &Path, binding: &Binding) -> Result<(u64, u64)> {
    let git = folder.join(".git");
    let directory = owned(&git, true)?;
    owned(&git.join("objects"), true)?;
    owned(&git.join("HEAD"), false)?;
    let config = git.join("config");
    let metadata = owned(&config, false)?;
    if metadata.len() > 64 * 1024 {
        return Err(Error::Denied);
    }
    let output = Command::new("/usr/bin/git")
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .current_dir("/")
        .args([
            "--no-pager", "config", "--file", "-", "--no-includes", "--null", "--get-regexp",
            r"^(remote\.origin\.(url|pushurl)|include(if)?\..*path|url\..*|core\.worktree|extensions\.worktreeconfig)$",
        ])
        .stdin(File::open(config).map_err(|_| Error::Storage)?)
        .stderr(Stdio::null())
        .output()
        .map_err(|_| Error::Unavailable)?;
    let values = Zeroizing::new(output.stdout);
    let name = format!("{}/{}", binding.owner, binding.name);
    let expected = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ];
    if !output.status.success()
        || !expected.into_iter().any(|prefix| {
            ["", ".git"].into_iter().any(|suffix| {
                values.as_slice()
                    == format!("remote.origin.url\n{prefix}{name}{suffix}\0").as_bytes()
            })
        })
    {
        return Err(Error::Denied);
    }
    Ok((directory.dev(), directory.ino()))
}

// Refuse launchers and scripts even under an approved filename. The trusted
// host still verifies the installed application's publisher and signature.
fn native(magic: [u8; 4]) -> bool {
    #[cfg(target_os = "linux")]
    {
        magic == *b"\x7fELF"
    }
    #[cfg(target_os = "macos")]
    {
        matches!(
            u32::from_be_bytes(magic),
            0xcffaedfe | 0xcafebabe | 0xcafebabf
        )
    }
}

fn fingerprint(executable: &Path) -> Result<String> {
    let path = executable.canonicalize().map_err(|_| Error::Unavailable)?;
    let m = path.symlink_metadata().map_err(|_| Error::Unavailable)?;
    if path.as_os_str() != executable.as_os_str()
        || !m.is_file()
        || m.mode() & 0o6022 != 0
        || m.mode() & 0o111 == 0
        || ![0, rustix::process::geteuid().as_raw()].contains(&m.uid())
        || m.len() > 512 * 1024 * 1024
    {
        return Err(Error::Denied);
    }
    let mut input = File::open(path)
        .map_err(|_| Error::Unavailable)?
        .take(m.len() + 1);
    let mut magic = [0u8; 4];
    input.read_exact(&mut magic).map_err(|_| Error::Denied)?;
    if !native(magic) {
        return Err(Error::Denied);
    }
    let mut h = Sha256::new();
    h.update(magic);
    let mut buffer = [0u8; 16384];
    loop {
        let n = input.read(&mut buffer).map_err(|_| Error::Storage)?;
        if n == 0 {
            break;
        }
        h.update(&buffer[..n]);
    }
    if input.limit() != 1 {
        return Err(Error::Stale);
    }
    Ok(hex::encode(h.finalize()))
}

struct Selection {
    folder: PathBuf,
    editor: Editor,
    identity: String,
    digest: String,
}
impl Selection {
    fn inspect(ws: &mut Workspace, b: &Binding, folder: &Path, editor: Editor) -> Result<Self> {
        b.validate()?;
        if ws.device() != b.device || ws.workspace() != b.workspace || !ws.can_delegate()? {
            return Err(Error::Denied);
        }
        let text = folder.to_str().ok_or(Error::Invalid)?;
        if !folder.is_absolute()
            || text.chars().any(char::is_control)
            || folder
                .canonicalize()
                .map_err(|_| Error::Unavailable)?
                .as_os_str()
                != folder.as_os_str()
            || editor.executable().starts_with(folder)
        {
            return Err(Error::Denied);
        }
        let root = owned(folder, true)?;
        let repository = origin(folder, b)?;
        let digest = fingerprint(editor.executable())?;
        let identity = json!([
            b.workspace,
            ws.incarnation(),
            b.device,
            b.generation,
            b.repository,
            b.owner,
            b.name,
            b.installation,
            b.account,
            b.private,
            b.base,
            text,
            root.dev(),
            root.ino(),
            repository,
            editor.executable(),
            digest
        ])
        .to_string();
        Ok(Self {
            folder: folder.into(),
            editor,
            identity: hex::encode(Sha256::digest(identity.as_bytes())),
            digest,
        })
    }

    fn confirm(
        &self,
        ws: &mut Workspace,
        b: &Binding,
        review: impl FnOnce(Review<'_>) -> bool,
    ) -> Result<()> {
        if !review(Review {
            binding: b,
            folder: &self.folder,
            executable: self.editor.executable(),
            sha256: &self.digest,
        }) {
            return Err(Error::Cancelled);
        }
        if Self::inspect(ws, b, &self.folder, self.editor)?.identity != self.identity {
            return Err(Error::Stale);
        }
        Ok(())
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(self.editor.executable());
        cmd.current_dir("/")
            .arg(&self.folder)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Preserve only desktop discovery, never the parent's tokens, Git
        // overrides, loader variables, shell flags or editor configuration.
        #[cfg(test)]
        if self.editor == Editor::Probe {
            return cmd;
        }
        for key in [
            "HOME",
            "USER",
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "XDG_RUNTIME_DIR",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd
    }
}

/// One private local profile outside all repositories and exported workspaces.
/// Use the controller's current independently verified binding on every call.
pub struct Profile {
    directory: PathBuf,
    db: Connection,
}

impl Profile {
    pub fn open(directory: &Path) -> Result<Self> {
        let mut db = private_ledger(&directory.join("github-editor-v1.sqlite"))?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let app: u32 = tx.pragma_query_value(None, "application_id", |r| r.get(0))?;
        let version: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        const SCHEMA: &str = "CREATE TABLE editors(workspace TEXT PRIMARY KEY, folder TEXT NOT NULL, executable TEXT NOT NULL, identity TEXT NOT NULL) STRICT";
        let tables = tx
            .prepare("SELECT sql FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*' LIMIT 2")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        match (app, version) {
            (0, 0) if tables.is_empty() => {
                tx.execute(SCHEMA, [])?;
                tx.execute_batch("PRAGMA application_id=0x46454431; PRAGMA user_version=1;")?;
            }
            (0x46454431, 1) if tables == [SCHEMA] => {}
            _ => return Err(Error::Denied),
        }
        tx.commit()?;
        Ok(Self {
            directory: directory.into(),
            db,
        })
    }

    /// Select a checkout and installed editor. This never launches anything.
    pub fn configure(
        &self,
        ws: &mut Workspace,
        binding: &Binding,
        folder: &Path,
        editor: Editor,
        review: impl FnOnce(Review<'_>) -> bool,
    ) -> Result<()> {
        if self.directory.starts_with(folder) {
            return Err(Error::Denied);
        }
        let s = Selection::inspect(ws, binding, folder, editor)?;
        s.confirm(ws, binding, review)?;
        self.db.execute(
            "INSERT OR REPLACE INTO editors VALUES(?,?,?,?)",
            params![
                binding.workspace,
                folder.to_str(),
                editor.executable().to_str(),
                s.identity
            ],
        )?;
        Ok(())
    }

    pub fn forget(&self, ws: &Workspace) -> Result<()> {
        self.db
            .execute("DELETE FROM editors WHERE workspace=?", [ws.workspace()])?;
        Ok(())
    }

    /// Spawn only after a distinct foreground review. The host must reap
    /// the child. A successful spawn proves neither a visible window nor a checkout.
    pub fn launch(
        &self,
        ws: &mut Workspace,
        binding: &Binding,
        review: impl FnOnce(Review<'_>) -> bool,
    ) -> Result<Child> {
        let current = || -> Result<(String, String, String)> {
            self.db
                .query_row(
                    "SELECT folder,executable,identity FROM editors WHERE workspace=?",
                    [binding.workspace.as_str()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?
                .ok_or(Error::Unavailable)
        };
        let before = current()?;
        let folder = Path::new(&before.0);
        if self.directory.starts_with(folder) {
            return Err(Error::Denied);
        }
        let s = Selection::inspect(ws, binding, folder, Editor::installed(&before.1)?)?;
        if s.identity != before.2 {
            return Err(Error::Stale);
        }
        s.confirm(ws, binding, review)?;
        if current()? != before || !ws.can_delegate()? {
            return Err(Error::Stale);
        }
        s.command().spawn().map_err(|_| Error::Unavailable)
    }
}

#[cfg(test)]
mod tests;
