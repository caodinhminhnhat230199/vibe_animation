//! wasm-bindgen bindings: load a file, advance an instance, fetch draw lists.

use std::sync::Arc;

use vbie_draw::Encoder;
use vbie_runtime::{File, Fit, Instance, Viewport};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WasmFile(Arc<File>);

#[wasm_bindgen]
impl WasmFile {
    /// Parses `.vbie` binary or `.vbie.json` bytes (auto-detected).
    pub fn load(bytes: &[u8]) -> Result<WasmFile, JsError> {
        let file = File::from_bytes(bytes).map_err(|e| JsError::new(&e.to_string()))?;
        Ok(WasmFile(Arc::new(file)))
    }
}

#[wasm_bindgen]
pub struct WasmInstance {
    inner: Instance,
    out: Encoder,
}

#[wasm_bindgen]
impl WasmInstance {
    #[wasm_bindgen(constructor)]
    pub fn new(
        file: &WasmFile,
        artboard: Option<String>,
        state_machine: Option<String>,
    ) -> Result<WasmInstance, JsError> {
        let inner = Instance::new(
            file.0.clone(),
            artboard.as_deref(),
            state_machine.as_deref(),
        )
        .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(WasmInstance {
            inner,
            out: Encoder::new(),
        })
    }

    pub fn advance(&mut self, dt: f32) -> bool {
        self.inner.advance(dt)
    }

    /// Encodes the frame into the instance's buffer and returns its length in bytes.
    /// Values of `fit` outside 0..=2 fall back to Contain, like the C ABI.
    pub fn draw(&mut self, width: f32, height: f32, fit: u32) -> usize {
        let fit = match fit {
            1 => Fit::Cover,
            2 => Fit::Fill,
            _ => Fit::Contain,
        };
        self.inner
            .draw(Viewport { width, height, fit }, &mut self.out);
        self.out.as_bytes().len()
    }

    /// Address of the buffer filled by `draw` in WASM linear memory. Valid only until the next call
    /// into WASM of any kind (ADR-0005); safe Rust, the JS side builds the view.
    pub fn draw_list_ptr(&self) -> usize {
        self.out.as_bytes().as_ptr() as usize
    }

    pub fn invalidate_paths(&mut self) {
        self.inner.invalidate_paths();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNCE: &str = include_str!("../../../../fixtures/bounce.vbie.json");

    #[test]
    fn draw_reports_length_and_address_of_the_buffer() {
        let file = WasmFile::load(BOUNCE.as_bytes()).ok().unwrap();
        let mut inst = WasmInstance::new(&file, None, None).ok().unwrap();
        let len = inst.draw(200.0, 200.0, 0);
        assert!(len > 0);
        assert_eq!(len, inst.out.as_bytes().len());
        assert_eq!(inst.draw_list_ptr(), inst.out.as_bytes().as_ptr() as usize);
    }
}
