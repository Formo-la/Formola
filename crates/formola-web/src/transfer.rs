//! A borrowed JS input. Copy at most one chunk at a time into linear memory.
//! The core still owns framing, limits, trailing data and digest validation.
use super::*;
use formola_core::Error;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "Uint8Array")]
    pub type Source;
    #[wasm_bindgen(method, getter)]
    fn length(this: &Source) -> f64;
    #[wasm_bindgen(method, catch)]
    fn subarray(this: &Source, start: u32, end: u32) -> std::result::Result<Vec<u8>, JsValue>;
}

#[wasm_bindgen]
impl Engine {
    pub fn import_stream(
        source: &Source,
        workspace: &str,
        person: &str,
        device: &str,
        incarnation: &str,
        suffix: &str,
        now_secs: u64,
    ) -> Result<Engine> {
        let size = source.length() as usize;
        if size > MAX_BYTES {
            return Err("limit".into());
        }
        const CHUNK: usize = 64 * 1024;
        // Share the staged decoder. Only a bounded preview or one-shot
        // import collects the stream into a complete engine.
        let mut restore =
            archive::Restore::new(workspace, person, device, incarnation, suffix, now_secs)?;
        let mut blocks = (0..size).step_by(CHUNK);
        let mut pending = Vec::new().into_iter();
        let mut error = None;
        let rows = std::iter::from_fn(|| {
            loop {
                if let Some(r) = pending.next() {
                    return Some(Ok(r));
                }
                let start = blocks.next()?;
                let end = size.min(start + CHUNK);
                let Ok(bytes) = source.subarray(start as u32, end as u32) else {
                    return Some(Err(Error::storage_error()));
                };
                if bytes.len() != end - start {
                    return Some(Err(Error::storage_error()));
                }
                let mut chunk = Vec::new();
                if let Err(e) = restore.accept(&bytes, &mut |row| chunk.push(row)) {
                    error = Some(e);
                    return Some(Err(Error::storage_error()));
                }
                pending = chunk.into_iter();
            }
        });
        let state = State::hydrate_rows(rows).map_err(|e| error.unwrap_or_else(|| code(e)))?;
        restore.finish()?;
        Ok(Self(View::Complete(state)))
    }
}
