//! Copy-on-write radix index over accepted rows. Every parent contains full
//! child anchors, never just SQLite row keys. A missing edge proves absence,
//! a missing or stale page is a hard failure. The record protects both roots.
use super::*;
use formola_store::{SyncPages, SyncReader};

/// AAD zero is reserved for immutable pages. Control versions start at one.
/// Each encryption in either domain uses a fresh random key and nonce.
const PAGE_VERSION: u64 = 0;
const MAX_DEPTH: usize = 32;
const LEAF_ROWS: usize = 16;
const LEAF_BYTES: usize = 32 * 1024;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Tree {
    anchor: Option<Anchor>,
    #[serde(skip)]
    loaded: Option<Box<Node>>,
    #[serde(skip)]
    dirty: bool,
}

#[derive(Serialize, Deserialize)]
enum Node {
    Branch(BTreeMap<u8, Tree>),
    Leaf(BTreeMap<String, Blob>),
}

#[derive(Serialize, Deserialize)]
struct Blob(#[serde(with = "secret_bytes")] Bytes);

fn slot(key: &str, depth: usize) -> Result<u8> {
    if depth >= MAX_DEPTH {
        return Err(Error::Limit);
    }
    let pair = hash(key.as_bytes())[depth / 2];
    Ok(if depth.is_multiple_of(2) {
        pair >> 4
    } else {
        pair & 15
    })
}

impl Tree {
    fn open(&self, w: Option<&SyncReader<'_>>) -> Result<Node> {
        let Some(anchor) = &self.anchor else {
            return Ok(Node::Leaf(BTreeMap::new()));
        };
        #[cfg(test)]
        {
            let (reads, writes, bytes) = IO.get();
            IO.set((reads + 1, writes, bytes));
        }
        let sealed = w.ok_or(Error::Continuity)?.page(&anchor.digest)?;
        let node: Node = decode(&anchor.open_bytes(PAGE_VERSION, sealed)?)?;
        match &node {
            Node::Branch(children) => check(
                !children.is_empty() && children.iter().all(|(n, t)| *n < 16 && t.anchor.is_some()),
            )?,
            Node::Leaf(rows) => check((1..=LEAF_ROWS).contains(&rows.len()))?,
        }
        Ok(node)
    }

    fn load(&mut self, w: Option<&SyncReader<'_>>) -> Result<&mut Node> {
        if self.loaded.is_none() {
            self.loaded = Some(Box::new(self.open(w)?));
        }
        self.loaded.as_deref_mut().ok_or(Error::Continuity)
    }

    pub(super) fn get(
        &mut self,
        w: Option<&SyncReader<'_>>,
        key: &str,
        depth: usize,
    ) -> Result<Option<&[u8]>> {
        match self.load(w)? {
            Node::Leaf(rows) => Ok(rows.get(key).map(|v| v.0.as_slice())),
            Node::Branch(children) => match children.get_mut(&slot(key, depth)?) {
                Some(child) => child.get(w, key, depth + 1),
                None => Ok(None),
            },
        }
    }

    pub(super) fn put(
        &mut self,
        w: Option<&SyncReader<'_>>,
        key: String,
        row: Bytes,
        depth: usize,
    ) -> Result<()> {
        self.dirty = true;
        let node = self.load(w)?;
        match node {
            Node::Branch(children) => {
                children
                    .entry(slot(&key, depth)?)
                    .or_default()
                    .put(w, key, row, depth + 1)
            }
            Node::Leaf(rows) => {
                rows.insert(key, Blob(row));
                if rows.len() > LEAF_ROWS
                    || (rows.len() > 1
                        && rows.values().map(|r| r.0.len()).sum::<usize>() > LEAF_BYTES)
                {
                    let mut children = BTreeMap::<u8, Tree>::new();
                    for (key, value) in std::mem::take(rows) {
                        children.entry(slot(&key, depth)?).or_default().put(
                            w,
                            key,
                            value.0,
                            depth + 1,
                        )?;
                    }
                    *node = Node::Branch(children);
                }
                Ok(())
            }
        }
    }

    /// Encode from changed leaves upwards, forgetting transient plaintext
    /// before the next replay page. The caller commits one atomic delta.
    pub(super) fn seal(&mut self, delta: &mut SyncPages) -> Result<()> {
        let loaded = self.loaded.take();
        if !self.dirty {
            return Ok(());
        }
        let mut node = loaded.ok_or(Error::Continuity)?;
        if let Node::Branch(children) = &mut *node {
            for child in children.values_mut() {
                child.seal(delta)?;
            }
        }
        let (anchor, mut sealed) =
            Anchor::seal_bytes(Zeroizing::new(encode(&node)?), PAGE_VERSION)?;
        if sealed.len() > 8 * 1024 * 1024 {
            return Err(Error::Limit);
        }
        if let Some(old) = self.anchor.take() {
            delta.removed.push(old.digest);
        }
        delta
            .inserted
            .push((anchor.digest, std::mem::take(&mut *sealed)));
        self.anchor = Some(anchor);
        self.dirty = false;
        Ok(())
    }

    /// Complete traversal for checkpoints, integrity checks and global
    /// decisions. Read committed pages, then let the caller overlay edits.
    pub(super) fn visit(
        &self,
        w: Option<&SyncReader<'_>>,
        depth: usize,
        emit: &mut impl FnMut(&str, &[u8]) -> Result<()>,
    ) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(Error::Limit);
        }
        match self.open(w)? {
            Node::Branch(children) => {
                for child in children.values() {
                    child.visit(w, depth + 1, emit)?;
                }
            }
            Node::Leaf(rows) => {
                for (key, row) in rows {
                    emit(&key, &row.0)?;
                }
            }
        }
        Ok(())
    }
}
