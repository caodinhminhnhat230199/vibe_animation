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

    /// Values of `fit` outside 0..=2 fall back to Contain, like the C ABI.
    // ponytail: draw_list trả Vec<u8> nên copy mỗi frame; chuyển sang view vào bộ nhớ WASM ở P1 (cần ADR cho unsafe)
    pub fn draw_list(&mut self, width: f32, height: f32, fit: u32) -> Vec<u8> {
        let fit = match fit {
            1 => Fit::Cover,
            2 => Fit::Fill,
            _ => Fit::Contain,
        };
        self.inner
            .draw(Viewport { width, height, fit }, &mut self.out);
        self.out.as_bytes().to_vec()
    }

    pub fn invalidate_paths(&mut self) {
        self.inner.invalidate_paths();
    }
}
