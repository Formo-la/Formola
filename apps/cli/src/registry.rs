//! Trusted setup only. A registered locator is never a caller-provided file name.
use crate::{Fault, Result, invalid, new_id, wire};
use formola_store::{Removal, Workspace};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

mod leaving;

const MAX_MANIFEST: usize = 8 * 1024 * 1024;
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
        match path.symlink_metadata() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(json!({"stores":{},"generation":"0"}));
            }
            Err(error) => return Err(error.into()),
            Ok(_) => owned(&path, false)?,
        }
        // A duplicate key can otherwise silently discard a registration at
        // the next save. Validate one bounded snapshot for the whole call.
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_MANIFEST as u64 + 1)
            .read_to_end(&mut bytes)?;
        let corrupt = || Fault::new("storage");
        let v = wire::document(&bytes, MAX_MANIFEST).map_err(|error| {
            if error.code() == "limit" {
                error.into()
            } else {
                corrupt()
            }
        })?;
        let stores = v["stores"].as_object().ok_or_else(corrupt)?;
        if v.as_object().is_none_or(|obj| {
            obj.keys()
                .any(|k| !matches!(k.as_str(), "stores" | "generation" | "default"))
        }) || !v["generation"].as_str().is_some_and(formola_core::valid_id)
            || v.get("default")
                .is_some_and(|id| !id.as_str().is_some_and(|id| stores.contains_key(id)))
            || stores.iter().any(|(id, slot)| {
                !formola_core::valid_id(id) || !slot.as_str().is_some_and(formola_core::valid_id)
            })
        {
            return Err(corrupt());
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
        if data.len() > MAX_MANIFEST {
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
        let path = self.slot(&slot);
        let store = match kind {
            "create" => Workspace::create(&path, arg),
            "sample" => Workspace::sample(&path),
            "import" => Workspace::import(&path, Path::new(arg)),
            "import-archive" => Workspace::import_archive(&path, Path::new(arg)),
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

    /// Show a complete store that another trusted program of this installation
    /// left in an unused slot, such as a workspace joined from another device.
    /// Asking again changes nothing. A store without an entry stays invisible.
    pub fn register(&self, id: &str, slot: &str) -> Result<Value> {
        if !formola_core::valid_id(id) || !formola_core::valid_id(slot) {
            return Err(invalid());
        }
        let _lease = self.lock()?;
        let mut data = self.manifest()?;
        let stores = data["stores"].as_object().ok_or_else(invalid)?;
        match stores.get(id) {
            Some(current) if current == slot => return Ok(summary(&self.registered(&data, id)?)),
            Some(_) => return Err(Fault::new("conflict")),
            None if stores.values().any(|taken| taken == slot) => {
                return Err(Fault::new("denied"));
            }
            None => {}
        }
        let path = self.slot(slot);
        if !path.try_exists()? {
            return Err(Fault::new("absent"));
        }
        owned(&path, false)?;
        let store = Workspace::open(&path, id)?;
        data["stores"][id] = slot.into();
        self.save(data)?;
        Ok(summary(&store))
    }

    pub fn select(&self, id: &str) -> Result<Value> {
        let _lease = self.lock()?;
        let mut data = self.manifest()?;
        let info = summary(&self.registered(&data, id)?);
        data["default"] = id.into();
        self.save(data)?;
        Ok(info)
    }

    #[cfg(feature = "powers")]
    pub fn locate(&self, id: &str) -> Result<PathBuf> {
        self.path(&self.manifest()?, id)
    }

    fn registered(&self, data: &Value, id: &str) -> Result<Workspace> {
        Ok(Workspace::open(&self.path(data, id)?, id)?)
    }

    fn slot(&self, slot: &str) -> PathBuf {
        self.0.join(format!("{slot}.sqlite"))
    }

    fn path(&self, data: &Value, id: &str) -> Result<PathBuf> {
        if !formola_core::valid_id(id) {
            return Err(invalid());
        }
        let path = self.slot(data["stores"][id].as_str().ok_or(Fault::new("absent"))?);
        owned(&path, false)?;
        Ok(path)
    }

    pub fn workspace(&self, id: Option<&str>) -> Result<Workspace> {
        let data = self.manifest()?;
        let chosen = id
            .or_else(|| data["default"].as_str())
            .ok_or(Fault::new("absent"))?;
        self.registered(&data, chosen)
    }

    pub fn upgrade(&self, id: Option<&str>, backup: &Path) -> Result<Value> {
        if !backup.is_absolute() {
            return Err(invalid());
        }
        let _lease = self.lock()?;
        let data = self.manifest()?;
        let chosen = id
            .or_else(|| data["default"].as_str())
            .ok_or(Fault::new("absent"))?;
        let path = self.path(&data, chosen)?;
        Workspace::upgrade(&path, chosen, backup)?;
        // The migration may have committed even if reopening or verification
        // fails. Preserve that uncertainty for recovery.
        Workspace::open(&path, chosen)
            .and_then(|mut store| store.verify())
            .map_err(|error| Fault {
                code: error.code(),
                unknown: true,
            })?;
        Ok(json!({"workspace":chosen,"completed":true}))
    }

    pub fn list(&self, limit: usize, cursor: Option<&str>) -> Result<Value> {
        let data = self.manifest()?;
        let generation = data["generation"].as_str().ok_or_else(invalid)?;
        let offset = match cursor {
            None => 0,
            Some(c) if c.len() > 512 => return Err(invalid()),
            Some(c) => c
                .split_once(':')
                .filter(|(g, _)| *g == generation)
                .and_then(|(_, n)| n.parse::<usize>().ok().filter(|i| i.to_string() == n))
                .ok_or(Fault::new("cursor_reset"))?,
        };
        let entries = data["stores"].as_object().ok_or_else(invalid)?;
        if offset > entries.len() || !(1..=100).contains(&limit) {
            return Err(invalid());
        }
        let mut items = vec![];
        for id in entries.keys().skip(offset).take(limit) {
            let item = match self.registered(&data, id) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_needs_a_registered_legacy_workspace_and_absolute_backup() {
        let home = tempfile::tempdir().unwrap();
        let registry = Registry(home.path().into());
        let target = home.path().join("old.sqlite");
        assert_eq!(registry.upgrade(None, &target).unwrap_err().code, "absent");
        let first = registry.setup("create", "Core").unwrap();
        let id = first["workspace"].as_str().unwrap();
        registry.select(id).unwrap();
        assert_eq!(
            registry
                .upgrade(Some(id), Path::new("old.sqlite"))
                .unwrap_err()
                .code,
            "invalid"
        );
        assert_eq!(
            registry.upgrade(None, &target).unwrap_err().code,
            "incompatible"
        );
        assert!(!target.exists());
        registry.workspace(None).unwrap().verify().unwrap();
    }

    #[test]
    fn a_store_from_another_device_appears_once_and_keeps_its_identity() {
        let home = tempfile::tempdir().unwrap();
        let registry = Registry(home.path().into());
        let mine = registry.setup("create", "Mine").unwrap();
        let slot = new_id();
        let path = home.path().join(format!("{slot}.sqlite"));
        let store = Workspace::create(&path, "Theirs").unwrap();
        let (id, person, device) = (
            store.workspace().to_owned(),
            store.person().to_owned(),
            store.device().to_owned(),
        );
        drop(store);
        let code = |id: &str, slot: &str| registry.register(id, slot).unwrap_err().code;
        assert_eq!(registry.list(10, None).unwrap()["items"][1], Value::Null);
        assert_eq!(code(&id, "../outside"), "invalid");
        assert_eq!(code(&id, &new_id()), "absent");
        // The slot holds a different workspace than the one that was named.
        assert_eq!(code(&new_id(), &slot), "denied");

        let shown = registry.register(&id, &slot).unwrap();
        assert_eq!(shown["name"], "Theirs");
        assert_eq!(registry.register(&id, &slot).unwrap(), shown);
        let open = registry.workspace(Some(&id)).unwrap();
        assert_eq!((open.person(), open.device()), (&*person, &*device));
        assert_eq!(code(&id, &new_id()), "conflict");
        let first = mine["workspace"].as_str().unwrap();
        assert_eq!(code(first, &slot), "conflict");
        assert_eq!(code(&new_id(), &slot), "denied");
    }

    #[test]
    fn corrupt_registry_cannot_be_rewritten_as_valid() {
        let home = tempfile::tempdir().unwrap();
        let registry = Registry(home.path().into());
        let first = registry.setup("create", "Core").unwrap();
        let id = first["workspace"].as_str().unwrap();
        let path = home.path().join("registry.json");
        let original = fs::read_to_string(&path).unwrap();
        for corrupted in [
            original.replacen("{", r#"{"stores":{},"#, 1),
            original.replacen(id, "../outside", 1),
            original.replacen("{", r#"{"default":"missing","#, 1),
        ] {
            fs::write(&path, &corrupted).unwrap();
            assert_eq!(
                registry.setup("create", "Other").unwrap_err().code,
                "storage"
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), corrupted);
        }
        fs::write(&path, original).unwrap();
        registry.setup("create", "Other").unwrap();
        let first = registry.list(1, None).unwrap();
        let cursor = first["next"].as_str().unwrap();
        let last = registry.list(1, Some(cursor)).unwrap();
        assert_ne!(
            first["items"][0]["workspace"],
            last["items"][0]["workspace"]
        );
        assert_eq!(last["next"], Value::Null);
        registry.select(id).unwrap();
        assert_eq!(
            registry.list(1, Some(cursor)).unwrap_err().code,
            "cursor_reset"
        );
    }
}
