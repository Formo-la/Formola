//! A borrowed JS input. Copy at most one chunk at a time into linear memory.
//! The core still owns framing, limits, trailing data and digest validation.
use super::*;
use std::io::{BufReader, Error, ErrorKind, Read};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "Uint8Array")]
    pub type Source;
    #[wasm_bindgen(method, getter)]
    fn length(this: &Source) -> f64;
    #[wasm_bindgen(method, catch)]
    fn subarray(this: &Source, start: u32, end: u32) -> std::result::Result<Vec<u8>, JsValue>;
}

struct Input<'a> {
    source: &'a Source,
    index: usize,
    size: usize,
}

impl Read for Input<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let count = out.len().min(self.size - self.index);
        if count == 0 {
            return Ok(0);
        }
        let end = self.index + count;
        let bytes = self
            .source
            .subarray(self.index as u32, end as u32)
            .map_err(|_| Error::from(ErrorKind::InvalidData))?;
        if bytes.len() != count {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        out[..count].copy_from_slice(&bytes);
        self.index = end;
        Ok(count)
    }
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
        let input = BufReader::with_capacity(
            64 * 1024,
            Input {
                source,
                index: 0,
                size,
            },
        );
        let mut state = State::read_jsonl(input, workspace, person, device, incarnation, suffix)
            .map_err(code)?;
        state.start_import_grace(now_secs).map_err(code)?;
        Ok(Self(View::Complete(state)))
    }
}
