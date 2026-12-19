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
        let input = (0..size).step_by(CHUNK).map(|start| {
            let end = size.min(start + CHUNK);
            let bytes = source
                .subarray(start as u32, end as u32)
                .map_err(|_| Error::storage_error())?;
            if bytes.len() != end - start {
                return Err(Error::storage_error());
            }
            Ok(bytes)
        });
        let mut state = State::import_chunks(input, workspace, person, device, incarnation, suffix)
            .map_err(code)?;
        state.start_import_grace(now_secs).map_err(code)?;
        Ok(Self(View::Complete(state)))
    }
}
