//! wasm-bindgen bindings: load a file, advance an instance, fetch draw lists.

use std::sync::Arc;

use vbie_draw::Encoder;
use vbie_runtime::{
    File, Fit, Instance, PointerKind, Viewport, events_json, inputs_json, vm_properties_json,
};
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
    /// Values of `fit` outside 0..=3 fall back to Contain, like the C ABI.
    pub fn draw(&mut self, width: f32, height: f32, fit: u32) -> usize {
        let fit = match fit {
            1 => Fit::Cover,
            2 => Fit::Fill,
            3 => Fit::Layout,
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

    pub fn set_bool(&mut self, name: &str, value: bool) -> bool {
        self.inner.set_bool(name, value)
    }

    pub fn set_number(&mut self, name: &str, value: f32) -> bool {
        self.inner.set_number(name, value)
    }

    pub fn fire_trigger(&mut self, name: &str) -> bool {
        self.inner.fire_trigger(name)
    }

    pub fn get_bool(&self, name: &str) -> Option<bool> {
        self.inner.get_bool(name)
    }

    pub fn get_number(&self, name: &str) -> Option<f32> {
        self.inner.get_number(name)
    }

    /// The state machine's inputs as JSON (`inputs_json`).
    pub fn inputs(&self) -> String {
        inputs_json(&self.inner.inputs())
    }

    /// Drains the queued events as JSON (`events_json`); `"[]"` when none.
    pub fn events(&mut self) -> String {
        events_json(&self.inner.drain_events())
    }

    /// Queues a pointer event in view space; `kind` outside 0..=3 returns false.
    pub fn pointer(&mut self, kind: u32, x: f32, y: f32) -> bool {
        PointerKind::from_u32(kind).is_some_and(|k| self.inner.pointer(k, x, y))
    }

    /// Delivers a keyboard event (`key_code`, `down`) to active `KeyboardListener`s.
    pub fn key(&mut self, key_code: &str, down: bool) -> bool {
        self.inner.key(key_code, down)
    }

    pub fn reset(&mut self) {
        self.inner.reset();
    }

    pub fn set_text(&mut self, name: &str, value: &str) -> bool {
        self.inner.set_text(name, value)
    }

    pub fn get_text(&self, name: &str) -> Option<String> {
        self.inner.get_text(name).map(str::to_owned)
    }

    pub fn vm_properties(&self) -> String {
        vm_properties_json(&self.inner.vm_properties())
    }

    pub fn vm_set_number(&mut self, name: &str, value: f32) -> bool {
        self.inner.vm_set_number(name, value)
    }

    pub fn vm_get_number(&self, name: &str) -> Option<f32> {
        self.inner.vm_get_number(name)
    }

    pub fn vm_set_bool(&mut self, name: &str, value: bool) -> bool {
        self.inner.vm_set_bool(name, value)
    }

    pub fn vm_get_bool(&self, name: &str) -> Option<bool> {
        self.inner.vm_get_bool(name)
    }

    pub fn vm_set_string(&mut self, name: &str, value: &str) -> bool {
        self.inner.vm_set_string(name, value)
    }

    pub fn vm_get_string(&self, name: &str) -> Option<String> {
        self.inner.vm_get_string(name).map(str::to_owned)
    }

    pub fn vm_set_color(&mut self, name: &str, value: u32) -> bool {
        self.inner.vm_set_color(name, value)
    }

    pub fn vm_get_color(&self, name: &str) -> Option<u32> {
        self.inner.vm_get_color(name)
    }

    pub fn vm_fire_trigger(&mut self, name: &str) -> bool {
        self.inner.vm_fire_trigger(name)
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

    #[test]
    fn state_machine_api() {
        let src = include_str!("../../../../fixtures/button.vbie.json");
        let file = WasmFile::load(src.as_bytes()).ok().unwrap();
        let mut inst = WasmInstance::new(&file, None, Some("Button".into()))
            .ok()
            .unwrap();
        assert!(inst.set_bool("hover", true));
        assert_eq!(inst.get_bool("hover"), Some(true));
        assert_eq!(inst.get_number("hover"), None);
        assert!(!inst.set_number("nope", 1.0));
        assert!(inst.fire_trigger("success"));
        assert_eq!(
            inst.inputs(),
            r#"[{"name":"hover","type":"bool","value":true},{"name":"pressed","type":"bool","value":false},{"name":"success","type":"trigger"}]"#
        );
        inst.reset();
        assert!(!inst.pointer(2, 100.0, 100.0), "no draw yet");
        inst.draw(200.0, 200.0, 0);
        assert!(inst.pointer(2, 100.0, 100.0));
        assert!(!inst.pointer(9, 0.0, 0.0));
        assert!(inst.pointer(0, 100.0, 100.0));
        inst.advance(0.1);
        inst.advance(0.1);
        assert!(inst.events().contains(r#"{"name":"press","payload":""}"#));
        assert_eq!(inst.events(), "[]");
        assert_eq!(inst.get_bool("hover"), Some(true));
        inst.reset();
        assert_eq!(inst.get_bool("hover"), Some(false));
    }

    #[test]
    fn text_api() {
        let src = r##"{
          "format": "vbie",
          "version": { "major": 1, "minor": 2 },
          "minRuntime": { "major": 1, "minor": 2 },
          "objects": [
            { "type": "Artboard", "id": 1, "name": "Main", "width": 200, "height": 100 },
            { "type": "Text", "id": 2, "parentId": 1, "name": "Title", "width": 160, "height": 40 },
            { "type": "TextRun", "id": 3, "parentId": 2, "name": "label", "text": "Initial", "color": "#FF000000" }
          ]
        }"##;
        let file = WasmFile::load(src.as_bytes()).ok().unwrap();
        let mut inst = WasmInstance::new(&file, None, None).ok().unwrap();
        assert_eq!(inst.get_text("label").as_deref(), Some("Initial"));
        assert_eq!(inst.get_text("missing"), None);
        assert!(inst.set_text("label", "Updated"));
        assert_eq!(inst.get_text("label").as_deref(), Some("Updated"));
        assert!(!inst.set_text("missing", "x"));
        inst.reset();
        assert_eq!(inst.get_text("label").as_deref(), Some("Initial"));
    }
}
