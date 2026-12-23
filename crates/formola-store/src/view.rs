//! A generation-bound projection for trusted adapters. Never keep a SQLite
//! transaction open across consent, network calls or external callbacks.
use super::*;

/// Metadata at one validated local generation. No workspace content, cursor
/// cache, sync payload or database connection is cloned. Every subsequent
/// query either uses that generation or rejects the stale view.
pub struct ReadView<'a> {
    workspace: &'a Workspace,
    generation: u64,
    sync_version: u64,
    head: u64,
    cursor: String,
    owner: bool,
    sample: bool,
    shared: bool,
}

pub(super) fn generation(db: &Connection) -> Result<u64> {
    Ok(db
        .prepare_cached("SELECT generation FROM metadata WHERE id=1")?
        .query_row([], |r| r.get(0))?)
}

impl Workspace {
    /// Capture the generation and compact policy metadata. This confers no
    /// rights on a peer. A host still needs its own current authorization.
    pub fn read_view(&self) -> Result<ReadView<'_>> {
        self.read(|db,h| {
            let sync_version = db.prepare_cached(
                "SELECT COALESCE((SELECT version FROM sync_record WHERE id=1 AND length(sealed)>0),0)"
            )?.query_row([], |r| r.get(0))?;
            Ok(ReadView {
                workspace: self,
                generation: generation(db)?,
                sync_version,
                head: h.head(),
                cursor: h.cursor(pages::history_len(db)?),
                owner: h.owner(),
                sample: h.is_sample(),
                shared: h.shared(),
            })
        })
    }
}

impl ReadView<'_> {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    /// Zero means no local sync record. A version does not prove that the
    /// trusted adapter has authenticated the current encrypted acceptance.
    pub fn sync_version(&self) -> u64 {
        self.sync_version
    }
    pub fn head(&self) -> u64 {
        self.head
    }
    pub fn cursor(&self) -> &str {
        &self.cursor
    }
    pub fn is_owner(&self) -> bool {
        self.owner
    }
    pub fn is_sample(&self) -> bool {
        self.sample
    }
    pub fn shared(&self) -> bool {
        self.shared
    }
    /// Run a local query only if the generation still matches. Use a new
    /// view and repeat all policy checks after a stale result.
    pub fn query(&self, method: &str, params: &Value, cancel: &dyn Fn() -> bool) -> Result<Value> {
        Ok(self
            .workspace
            .query_at(method, params, cancel, Some(self.generation))?
            .0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_view_refuses_another_writers_policy_or_projection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store");
        let w = Workspace::create(&path, "Core").unwrap();
        let mut other = Workspace::open(&path, w.workspace()).unwrap();
        let view = w.read_view().unwrap();
        let args = json!({"op":random(),"incarnation":w.incarnation(),"issue":random(),"fields":{"title":"Visible"}});
        assert_eq!(view.sync_version(), 0);
        assert_eq!(
            view.query("issue.create", &args, &|| false)
                .unwrap_err()
                .code(),
            "invalid"
        );
        assert_eq!(
            view.query("workspace.status", &json!({}), &|| false)
                .unwrap()["changeCursor"],
            view.cursor()
        );
        other.execute("issue.create", &args, &|| false).unwrap();
        assert_eq!(
            view.query("issue.count", &json!({}), &|| false)
                .unwrap_err()
                .code(),
            "stale"
        );
        assert_eq!(
            w.read_view()
                .unwrap()
                .query("issue.count", &json!({}), &|| false)
                .unwrap()["counts"]["open"],
            1
        );
    }
}
