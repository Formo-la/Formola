//! Bounded archive transitions. Only the host's final checked transaction
//! can register a workspace. A decoder never returns an engine handle.
use super::*;
use formola_core::rows::{ArchiveReader, ArchiveWriter, Audit, MAX_LINE};

#[wasm_bindgen]
pub struct Restore {
    input: ArchiveReader,
    tail: Vec<u8>,
}

#[wasm_bindgen]
impl Restore {
    #[wasm_bindgen(constructor)]
    pub fn new(
        workspace: &str,
        person: &str,
        device: &str,
        incarnation: &str,
        suffix: &str,
        now: u64,
    ) -> Result<Restore> {
        let fresh = State::new(workspace, "Import", person, device, incarnation).map_err(code)?;
        Ok(Self {
            input: ArchiveReader::new(fresh, suffix, now).map_err(code)?,
            tail: Vec::new(),
        })
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Result<Batch> {
        if bytes.len() > 1 << 20 {
            return Err("limit".into());
        }
        let mut page = Snapshot::default();
        self.accept(bytes, &mut |row| page.push(row))?;
        Ok(Batch {
            rows: page.rows,
            ..Batch::default()
        })
    }

    pub fn finish(self) -> Result<()> {
        if !self.tail.is_empty() {
            return Err("invalid".into());
        }
        self.input.finish().map_err(code)
    }
}

impl Restore {
    pub(super) fn accept(&mut self, bytes: &[u8], emit: &mut dyn FnMut(StorageRow)) -> Result<()> {
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            if self.tail.len() + part.len() > MAX_LINE {
                return Err("limit".into());
            }
            self.tail.extend_from_slice(part);
            if part.last() == Some(&b'\n') {
                for row in self.input.line(&self.tail).map_err(code)? {
                    emit(row);
                }
                self.tail.clear();
            }
        }
        Ok(())
    }
}

#[wasm_bindgen]
pub struct Inspection {
    audit: Audit,
    writer: Option<ArchiveWriter>,
    directory: Directory,
}

#[wasm_bindgen]
impl Inspection {
    #[wasm_bindgen(constructor)]
    pub fn new(meta: Batch, first: Batch, rebuild: bool) -> Result<Inspection> {
        let writer = if rebuild {
            None
        } else {
            let mut start = String::from("0");
            if let Some(mut row) = first.rows.into_iter().next() {
                if let Some(i) = row.data.iter().position(|b| *b == b'\n') {
                    row.data.truncate(i);
                }
                start = row.history_sequence().map_err(code)?;
            }
            let local = meta
                .rows
                .iter()
                .find(|r| r.kind == "local")
                .ok_or("storage")?;
            let mut w = ArchiveWriter::new(local, &start).map_err(code)?;
            for r in &meta.rows {
                if r.kind == "retired" {
                    w.reserve(&r.reservation_key().map_err(code)?)
                        .map_err(code)?;
                }
            }
            Some(w)
        };
        Ok(Self {
            audit: Audit::new(meta.rows).map_err(code)?,
            writer,
            directory: Directory::archive(),
        })
    }

    pub fn metadata(&self) -> String {
        let (workspace, incarnation, _, _, head) = self.audit.binding();
        let (name, prefix, sample) = self.audit.summary();
        json!({"workspace":workspace,"incarnation":incarnation,"head":head.to_string(),"name":name,"prefix":prefix,"sample":sample}).to_string()
    }

    pub fn references(&mut self, batch: Batch) -> Result<()> {
        for r in batch.rows {
            if let Some(w) = &mut self.writer
                && r.kind == "issue"
            {
                w.reserve(&r.reservation_key().map_err(code)?)
                    .map_err(code)?;
            }
            self.audit.reference(r).map_err(code)?;
        }
        Ok(())
    }

    pub fn begin(&mut self) -> Result<Vec<u8>> {
        self.audit.references_complete().map_err(code)?;
        self.writer
            .as_mut()
            .map_or(Ok(vec![]), |w| w.header().map_err(code))
    }

    pub fn inspect(&mut self, mut batch: Batch) -> Result<Vec<u8>> {
        batch.unpack_operations();
        let mut bytes = Vec::new();
        for row in batch.rows {
            if row.kind != "history" {
                self.logical(&row, None, &mut bytes)?;
                continue;
            }
            let end = history_end(&row.id)?;
            let n = row.data.split(|b| *b == b'\n').count();
            if n > HISTORY_PAGE || n > end {
                return Err("storage".into());
            }
            for (i, data) in row.data.split(|b| *b == b'\n').enumerate() {
                let entry = StorageRow {
                    kind: "history".into(),
                    id: format!("{:020}", end - n + i),
                    data: data.to_vec(),
                };
                self.logical(&entry, Some((end as u64, i as u8)), &mut bytes)?;
            }
        }
        Ok(bytes)
    }

    pub fn finish(mut self, generation: &str, seal: &[u8]) -> Result<Vec<u8>> {
        let (workspace, _, _, _, head) = self.audit.binding();
        let workspace = workspace.to_owned();
        drop(self.audit);
        self.directory.archive_pages(None)?;
        if self
            .directory
            .root(&workspace, generation, &head.to_string())?
            != seal
        {
            return Err("storage".into());
        }
        self.writer.ok_or("storage")?.finish().map_err(code)
    }
    pub fn rebuild(self) -> Result<Directory> {
        Ok(self.directory)
    }
}

impl Inspection {
    fn logical(
        &mut self,
        row: &StorageRow,
        offset: Option<(u64, u8)>,
        out: &mut Vec<u8>,
    ) -> Result<()> {
        let issue = self.audit.inspect(row).map_err(code)?;
        self.directory
            .archive_push(row, issue, offset)
            .map_err(code)?;
        if let Some(writer) = &mut self.writer
            && !matches!(row.kind.as_str(), "local" | "receipt" | "event")
        {
            out.extend(writer.row(row).map_err(code)?);
        }
        Ok(())
    }
}
