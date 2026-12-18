//! Trusted setup only. A registered locator is never a caller-provided file name.
use crate::{Fault, Result, invalid, new_id};
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub struct Registry(PathBuf);

fn owned(path: &Path, directory: bool) -> Result<()> {
    let meta = path.symlink_metadata()?;
    if (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
        return Err(Fault::new("denied"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.uid() != rustix::process::geteuid().as_raw()
            || meta.mode() & 0o077 != 0
            || (!directory && meta.nlink() != 1)
        {
            return Err(Fault::new("denied"));
        }
    }
    Ok(())
}

impl Registry {
    pub fn open() -> Result<Self> {
        let root = env::var_os("FORMOLA_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("XDG_DATA_HOME").map(|x| PathBuf::from(x).join("formola")))
            .or_else(|| env::var_os("HOME").map(|x| PathBuf::from(x).join(".local/share/formola")))
            .filter(|p| p.is_absolute())
            .ok_or_else(invalid)?;
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&root)?;
        owned(&root, true)?;
        if root.canonicalize()? != root {
            return Err(Fault::new("denied"));
        }
        #[cfg(target_os = "linux")]
        {
            let fs = rustix::fs::statfs(&root).map_err(io::Error::from)?;
            // NFS, SMB/CIFS, 9p and FUSE cannot provide our local locking contract.
            if matches!(
                fs.f_type as u64,
                0x6969 | 0x517b | 0xff534d42 | 0xfe534d42 | 0x01021997 | 0x65735546
            ) {
                return Err(Fault::new("unsupported"));
            }
        }
        Ok(Self(root))
    }

    fn manifest(&self) -> Result<Value> {
        let path = self.0.join("registry.json");
        if !path.try_exists()? {
            return Ok(json!({"stores":{},"generation":"0"}));
        }
        owned(&path, false)?;
        if path.metadata()?.len() > 8 * 1024 * 1024 {
            return Err(Fault::new("limit"));
        }
        let v: Value =
            serde_json::from_reader(File::open(path)?).map_err(|_| Fault::new("storage"))?;
        if !v["stores"].is_object() || !v["generation"].is_string() {
            return Err(Fault::new("storage"));
        }
        Ok(v)
    }

    fn lock(&self) -> Result<File> {
        let mut options = File::options();
        options.read(true).write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options
                .mode(0o600)
                .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
        }
        let path = self.0.join("setup.lock");
        if path.try_exists()? {
            owned(&path, false)?
        }
        let file = options.open(path)?;
        file.try_lock().map_err(|_| Fault::new("busy"))?;
        Ok(file)
    }

    fn save(&self, mut value: Value) -> Result<()> {
        value["generation"] = new_id().into();
        let mut tmp = NamedTempFile::new_in(&self.0)?;
        let data = serde_json::to_vec(&value).map_err(|_| invalid())?;
        if data.len() > 8 * 1024 * 1024 {
            return Err(Fault::new("limit"));
        }
        tmp.write_all(&data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.0.join("registry.json"))
            .map_err(|e| e.error)?;
        #[cfg(unix)]
        File::open(&self.0)?.sync_all().map_err(|_| Fault {
            code: "storage",
            unknown: true,
        })?;
        Ok(())
    }

    pub fn setup(&self, kind: &str, arg: &str) -> Result<Value> {
        let _lease = self.lock()?;
        let mut data = self.manifest()?;
        let slot = new_id();
        let path = self.0.join(format!("{slot}.sqlite"));
        let store = match kind {
            "create" => Workspace::create(&path, arg),
            "sample" => Workspace::sample(&path),
            "import" => Workspace::import(&path, Path::new(arg)),
            "restore" => Workspace::restore(&path, Path::new(arg)),
            "migrate-v1" => Workspace::migrate_v1(&path, Path::new(arg)),
            _ => return Err(invalid()),
        }?;
        if !data["stores"][store.workspace()].is_null() {
            return Err(Fault::new("storage"));
        }
        data["stores"][store.workspace()] = slot.into();
        self.save(data)?;
        Ok(summary(&store))
    }

    pub fn select(&self, id: &str) -> Result<Value> {
        let _lease = self.lock()?;
        let mut data = self.manifest()?;
        let info = summary(&self.workspace(Some(id))?);
        data["default"] = id.into();
        self.save(data)?;
        Ok(info)
    }

    pub fn locate(&self, id: &str) -> Result<PathBuf> {
        if !formola_core::valid_id(id) {
            return Err(invalid());
        }
        let data = self.manifest()?;
        let slot = data["stores"][id]
            .as_str()
            .filter(|s| formola_core::valid_id(s))
            .ok_or(Fault::new("absent"))?;
        let path = self.0.join(format!("{slot}.sqlite"));
        owned(&path, false)?;
        Ok(path)
    }

    pub fn workspace(&self, id: Option<&str>) -> Result<Workspace> {
        let data = self.manifest()?;
        let chosen = id
            .or_else(|| data["default"].as_str())
            .ok_or(Fault::new("absent"))?;
        Ok(Workspace::open(&self.locate(chosen)?, chosen)?)
    }

    pub fn list(&self, limit: usize, cursor: Option<&str>) -> Result<Value> {
        let data = self.manifest()?;
        let generation = data["generation"].as_str().ok_or_else(invalid)?;
        let offset = match cursor {
            None => 0,
            Some(c) => c
                .split_once(':')
                .filter(|(g, _)| *g == generation)
                .and_then(|(_, n)| n.parse::<usize>().ok())
                .ok_or(Fault::new("cursor_reset"))?,
        };
        let entries = data["stores"].as_object().ok_or_else(invalid)?;
        if offset > entries.len() || !(1..=100).contains(&limit) {
            return Err(invalid());
        }
        let mut items = vec![];
        for id in entries.keys().skip(offset).take(limit) {
            let item = match self.workspace(Some(id)) {
                Ok(ws) => summary(&ws),
                Err(e) => json!({"workspace":id,"error":e.code}),
            };
            items.push(item);
        }
        let end = offset + items.len();
        Ok(
            json!({"items":items,"selected":data["default"],"next":(end<entries.len()).then(||format!("{generation}:{end}"))}),
        )
    }
}
fn summary(w: &Workspace) -> Value {
    json!({"workspace":w.workspace(),"name":w.name(),"prefix":w.prefix(),"incarnation":w.incarnation()})
}
