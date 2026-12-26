//! wasm-bindgen bindings over `vbie-editor-core`: JSON in, JSON out, plus a zero-copy draw list.
//!
//! Every fallible method is a private `*_json` function returning `EditError`; the exported
//! wrapper turns the error into a `JsError` whose message is `error_json`'s text (`JsError`
//! cannot be built natively, so tests call the private methods).

mod agent;

use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};
use wasm_bindgen::prelude::*;

/// `{"code":"unknownId","message":"unknown object 99"}`
pub fn error_json(e: &EditError) -> String {
    serde_json::json!({ "code": e.code(), "message": e.to_string() }).to_string()
}

fn js(e: EditError) -> JsError {
    JsError::new(&error_json(&e))
}

#[wasm_bindgen]
pub struct WasmEditor(Editor);

impl Default for WasmEditor {
    fn default() -> Self {
        Self::new()
    }
}

impl WasmEditor {
    fn open_inner(bytes: &[u8]) -> Result<WasmEditor, EditError> {
        Editor::open(bytes).map(WasmEditor)
    }

    fn apply_json(&mut self, commands: &str) -> Result<String, EditError> {
        let created = self.0.apply(&parse_commands(commands)?)?;
        Ok(serde_json::json!({ "created": created }).to_string())
    }

    fn query_json(&mut self, query: &str) -> Result<String, EditError> {
        Ok(self.0.query(&parse_query(query)?)?.to_string())
    }

    fn import_figma_json(
        &mut self,
        json: &str,
        name: &str,
        x: f32,
        y: f32,
    ) -> Result<String, EditError> {
        let (id, report) = self.0.import_figma(json, name, [x, y])?;
        Ok(serde_json::json!({ "id": id, "report": report }).to_string())
    }

    fn import_psd_json(&mut self, bytes: &[u8], name: &str) -> Result<String, EditError> {
        let (id, report) = self.0.import_psd(bytes, name)?;
        Ok(serde_json::json!({ "id": id, "report": report }).to_string())
    }

    fn import_svg_json(
        &mut self,
        svg: &str,
        name: &str,
        x: f32,
        y: f32,
    ) -> Result<String, EditError> {
        let (id, report) = self.0.import_svg(svg, name, [x, y])?;
        Ok(serde_json::json!({ "id": id, "report": report }).to_string())
    }

    fn draw_json(&mut self, animation: Option<u32>, time: f32) -> Result<usize, EditError> {
        self.0.draw(animation, time)
    }

    fn render_frame_json(
        &mut self,
        animation: Option<u32>,
        time: f32,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, EditError> {
        self.0.render_frame(animation, time, width, height)
    }

    fn render_strip_json(
        &mut self,
        animation: Option<u32>,
        from: f32,
        to: f32,
        count: u32,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, EditError> {
        self.0
            .render_strip(animation, from, to, count, width, height)
    }

    fn tool_json(
        &mut self,
        name: &str,
        args: &str,
        selection: &[u32],
    ) -> Result<String, EditError> {
        agent::call(&mut self.0, name, args, selection)
    }

    fn set_editor_block_json(&mut self, json: &str) -> Result<(), EditError> {
        let value = serde_json::from_str(json).map_err(|_| EditError::BadEditorBlock)?;
        self.0.set_editor_block(value)
    }

    fn play_start_json(&mut self, id: u32) -> Result<(), EditError> {
        self.0.play_start(id)
    }

    fn play_advance_json(&mut self, dt: f32) -> Result<bool, EditError> {
        self.0.play_advance(dt)
    }

    fn play_pointer_json(&mut self, kind: u32, x: f32, y: f32) -> Result<bool, EditError> {
        self.0.play_pointer(kind, x, y)
    }

    fn play_set_bool_json(&mut self, name: &str, v: bool) -> Result<bool, EditError> {
        self.0.play_set_bool(name, v)
    }

    fn play_set_number_json(&mut self, name: &str, v: f32) -> Result<bool, EditError> {
        self.0.play_set_number(name, v)
    }

    fn play_fire_trigger_json(&mut self, name: &str) -> Result<bool, EditError> {
        self.0.play_fire_trigger(name)
    }

    fn play_inputs_json(&self) -> Result<String, EditError> {
        self.0.play_inputs()
    }

    fn play_events_json(&mut self) -> Result<String, EditError> {
        self.0.play_events()
    }

    fn play_current_states_json(&self) -> Result<String, EditError> {
        let states = self.0.play_current_states()?;
        Ok(serde_json::to_string(&states).unwrap_or_else(|_| "[]".into()))
    }

    fn play_layer_debug_states_json(&self) -> Result<String, EditError> {
        let v = self.0.play_layer_debug_states()?;
        Ok(serde_json::to_string(&v).unwrap_or_else(|_| "[]".into()))
    }

    fn play_draw_json(&mut self) -> Result<usize, EditError> {
        self.0.play_draw()
    }
}

#[wasm_bindgen]
impl WasmEditor {
    #[wasm_bindgen(constructor)]
    pub fn new() -> WasmEditor {
        WasmEditor(Editor::new())
    }

    pub fn open(bytes: &[u8]) -> Result<WasmEditor, JsError> {
        Self::open_inner(bytes).map_err(js)
    }

    pub fn apply(&mut self, commands: &str) -> Result<String, JsError> {
        self.apply_json(commands).map_err(js)
    }

    pub fn begin(&mut self) -> Result<(), JsError> {
        self.0.begin().map_err(js)
    }

    pub fn commit(&mut self) -> Result<(), JsError> {
        self.0.commit().map_err(js)
    }

    pub fn rollback(&mut self) -> Result<(), JsError> {
        self.0.rollback().map_err(js)
    }

    pub fn undo(&mut self) -> Result<bool, JsError> {
        self.0.undo().map_err(js)
    }

    pub fn redo(&mut self) -> Result<bool, JsError> {
        self.0.redo().map_err(js)
    }

    pub fn can_undo(&self) -> bool {
        self.0.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.0.can_redo()
    }

    pub fn revision(&self) -> u32 {
        self.0.revision()
    }

    pub fn dirty_mask(&self) -> u32 {
        self.0.dirty_mask()
    }

    pub fn clear_dirty_mask(&mut self) {
        self.0.clear_dirty_mask();
    }

    pub fn query(&mut self, query: &str) -> Result<String, JsError> {
        self.query_json(query).map_err(js)
    }

    pub fn set_active_artboard(&mut self, id: Option<u32>) -> Result<(), JsError> {
        self.0.set_active_artboard(id).map_err(js)
    }

    /// Encodes the frame at the pose (`animation` id or none, `time`) and returns its length
    /// in bytes.
    pub fn draw(&mut self, animation: Option<u32>, time: f32) -> Result<usize, JsError> {
        self.draw_json(animation, time).map_err(js)
    }

    /// A PNG of the first artboard at the pose, fitted into `width` × `height`.
    pub fn render_frame(
        &mut self,
        animation: Option<u32>,
        time: f32,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, JsError> {
        self.render_frame_json(animation, time, width, height)
            .map_err(js)
    }

    pub fn render_strip(
        &mut self,
        animation: Option<u32>,
        from: f32,
        to: f32,
        count: u32,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, JsError> {
        self.render_strip_json(animation, from, to, count, width, height)
            .map_err(js)
    }

    pub fn call_tool(
        &mut self,
        name: &str,
        args: &str,
        selection: &[u32],
    ) -> Result<String, JsError> {
        self.tool_json(name, args, selection).map_err(js)
    }

    /// Makes the next `draw` define every path and image again (a fresh replayer).
    pub fn invalidate_draw(&mut self) {
        self.0.invalidate_draw();
    }

    /// Address of the draw list in WASM linear memory. Valid only until the next call into
    /// WASM of any kind (ADR-0005); safe Rust, the JS side builds the view.
    pub fn draw_list_ptr(&self) -> usize {
        self.0.draw_list().as_ptr() as usize
    }

    pub fn save_json(&self) -> String {
        self.0.save_json()
    }

    pub fn export_binary(&self) -> Vec<u8> {
        self.0.export_binary()
    }

    /// JSON text of the editor block, `"null"` when absent.
    pub fn editor_block(&self) -> String {
        self.0
            .editor_block()
            .map_or_else(|| "null".to_string(), |v| v.to_string())
    }

    pub fn set_editor_block(&mut self, json: &str) -> Result<(), JsError> {
        self.set_editor_block_json(json).map_err(js)
    }
    /// `{"id":2,"report":{"width":…,"height":…,"nodes":…,"effects":…,"layouts":…,"skipped":{…}}}`; one undo step.
    pub fn import_figma(
        &mut self,
        json: &str,
        name: &str,
        x: f32,
        y: f32,
    ) -> Result<String, JsError> {
        self.import_figma_json(json, name, x, y).map_err(js)
    }

    /// `{"id":2,"report":{"width":…,"height":…,"layers":[{"name":…,"imageId":…,"boneId":…}],"skipped":{…},"simplified":{…}}}`;
    /// one undo step.
    pub fn import_psd(&mut self, bytes: &[u8], name: &str) -> Result<String, JsError> {
        self.import_psd_json(bytes, name).map_err(js)
    }

    /// Places a PNG or JPEG on the artboard, centered on (`x`, `y`) or in the middle; returns the Image id.
    pub fn import_image(
        &mut self,
        bytes: &[u8],
        name: &str,
        x: Option<f32>,
        y: Option<f32>,
    ) -> Result<u32, JsError> {
        self.0
            .import_image(bytes, name, x.zip(y).map(|(x, y)| [x, y]))
            .map_err(js)
    }

    /// `{"id":2,"report":{"width":…,"height":…,"paths":…,"skipped":{…}}}`; one undo step.
    pub fn import_svg(&mut self, svg: &str, name: &str, x: f32, y: f32) -> Result<String, JsError> {
        self.import_svg_json(svg, name, x, y).map_err(js)
    }

    /// Execute an artwork tool using a source supplied by the host, outside the JSON payload.
    pub fn reference_tool(
        &mut self,
        name: &str,
        json: &str,
        source: &[u8],
    ) -> Result<String, JsError> {
        if name.len() > 128 || json.len() > vbie_editor_core::tools::MAX_TOOL_ARG_BYTES {
            return Err(js(EditError::BadQuery(
                "artwork arguments are too large".into(),
            )));
        }
        let args = serde_json::from_str(json)
            .map_err(|error| js(EditError::BadQuery(error.to_string())))?;
        let result = vbie_editor_core::tools::call_reference_tool(&mut self.0, name, &args, source)
            .map_err(js)?;
        match result {
            vbie_editor_core::tools::ToolResult::Json(value) => Ok(value.to_string()),
            vbie_editor_core::tools::ToolResult::Png(_) => {
                Err(js(EditError::BadQuery("expected artwork report".into())))
            }
        }
    }

    /// Tags this document's clips (`copy` `source`); see `Editor::set_clip_source`.
    pub fn set_clip_source(&mut self, source: &str) {
        self.0.set_clip_source(source);
    }

    pub fn play_start(&mut self, id: u32) -> Result<(), JsError> {
        self.play_start_json(id).map_err(js)
    }

    pub fn play_stop(&mut self) {
        self.0.play_stop();
    }

    pub fn playing(&self) -> bool {
        self.0.playing()
    }

    pub fn play_advance(&mut self, dt: f32) -> Result<bool, JsError> {
        self.play_advance_json(dt).map_err(js)
    }

    pub fn play_pointer(&mut self, kind: u32, x: f32, y: f32) -> Result<bool, JsError> {
        self.play_pointer_json(kind, x, y).map_err(js)
    }

    pub fn play_set_bool(&mut self, name: &str, v: bool) -> Result<bool, JsError> {
        self.play_set_bool_json(name, v).map_err(js)
    }

    pub fn play_set_number(&mut self, name: &str, v: f32) -> Result<bool, JsError> {
        self.play_set_number_json(name, v).map_err(js)
    }

    pub fn play_fire_trigger(&mut self, name: &str) -> Result<bool, JsError> {
        self.play_fire_trigger_json(name).map_err(js)
    }

    pub fn play_inputs(&self) -> Result<String, JsError> {
        self.play_inputs_json().map_err(js)
    }

    pub fn play_events(&mut self) -> Result<String, JsError> {
        self.play_events_json().map_err(js)
    }

    pub fn play_current_states(&self) -> Result<String, JsError> {
        self.play_current_states_json().map_err(js)
    }

    pub fn play_key(&mut self, key_code: &str, down: bool) -> Result<bool, JsError> {
        self.0.play_key(key_code, down).map_err(js)
    }

    pub fn play_layer_debug_states(&self) -> Result<String, JsError> {
        self.play_layer_debug_states_json().map_err(js)
    }

    pub fn play_force_state(&mut self, layer_index: usize, state_id: u32) -> Result<bool, JsError> {
        self.0.play_force_state(layer_index, state_id).map_err(js)
    }

    pub fn play_vm_properties(&self) -> Result<String, JsError> {
        self.0.play_vm_properties().map_err(js)
    }

    pub fn play_vm_set_number(&mut self, name: &str, value: f32) -> Result<bool, JsError> {
        self.0.play_vm_set_number(name, value).map_err(js)
    }

    pub fn play_vm_set_bool(&mut self, name: &str, value: bool) -> Result<bool, JsError> {
        self.0.play_vm_set_bool(name, value).map_err(js)
    }

    pub fn play_vm_set_string(&mut self, name: &str, value: &str) -> Result<bool, JsError> {
        self.0.play_vm_set_string(name, value).map_err(js)
    }

    pub fn play_vm_set_color(&mut self, name: &str, value: u32) -> Result<bool, JsError> {
        self.0.play_vm_set_color(name, value).map_err(js)
    }

    pub fn play_vm_fire_trigger(&mut self, name: &str) -> Result<bool, JsError> {
        self.0.play_vm_fire_trigger(name).map_err(js)
    }

    pub fn play_draw(&mut self) -> Result<usize, JsError> {
        self.play_draw_json().map_err(js)
    }
}

/// The JSON Schema of one `apply` command.
#[wasm_bindgen]
pub fn command_schema() -> String {
    vbie_editor_core::command_schema().to_string()
}

#[wasm_bindgen]
pub fn tool_definitions() -> String {
    vbie_editor_core::tools::tool_definitions().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNCE: &[u8] = include_bytes!("../../../../fixtures/bounce.vbie.json");
    const BUTTON: &[u8] = include_bytes!("../../../../fixtures/button.vbie.json");

    #[test]
    fn error_json_has_code_and_message() {
        assert_eq!(
            error_json(&EditError::UnknownId(99)),
            r#"{"code":"unknownId","message":"unknown object 99"}"#
        );
    }

    #[test]
    fn apply_query_draw_round_trip() {
        let mut e = WasmEditor::open_inner(BOUNCE).unwrap();
        let out = e
            .apply_json(r#"[{"op":"create","object":{"type":"Shape","parentId":1}}]"#)
            .unwrap();
        assert_eq!(out, r#"{"created":[14]}"#);
        let a: serde_json::Value =
            serde_json::from_str(&e.query_json(r#"{"query":"artboard"}"#).unwrap()).unwrap();
        assert_eq!(
            a,
            serde_json::json!({"id":1,"name":"Main","width":200.0,"height":200.0})
        );
        assert!(e.0.undo().unwrap());
        e.set_clip_source("doc-1");
        let c: serde_json::Value =
            serde_json::from_str(&e.query_json(r#"{"query":"copy","ids":[2]}"#).unwrap()).unwrap();
        assert_eq!(c["source"], "doc-1");
    }

    #[test]
    fn draw_reports_length_and_address() {
        let mut e = WasmEditor::open_inner(BOUNCE).unwrap();
        let n = e.draw_json(None, 0.0).unwrap();
        assert!(n > 0);
        assert_eq!(n, e.0.draw_list().len());
        assert_eq!(e.draw_list_ptr(), e.0.draw_list().as_ptr() as usize);
        assert!(
            e.draw_json(None, 0.0).unwrap() < n,
            "later draws are deltas"
        );
        e.invalidate_draw();
        assert_eq!(e.draw_json(None, 0.0).unwrap(), n);
    }

    #[test]
    fn draw_takes_a_pose() {
        let mut e = WasmEditor::open_inner(BOUNCE).unwrap();
        assert!(e.draw_json(Some(6), 0.5).unwrap() > 0);
        let err = e.draw_json(Some(2), 0.0).unwrap_err();
        let j: serde_json::Value = serde_json::from_str(&error_json(&err)).unwrap();
        assert_eq!(j["code"], "notAnimation");
    }

    #[test]
    fn render_frame_returns_png() {
        let mut e = WasmEditor::open_inner(BOUNCE).unwrap();
        let png = e.render_frame_json(Some(6), 0.5, 20, 20).unwrap();
        assert_eq!(png[..4], [0x89, b'P', b'N', b'G']);
    }

    #[test]
    fn agent_tool_bridge_returns_json_and_png_with_bounded_input() {
        let mut e = WasmEditor::new();
        let defs: serde_json::Value = serde_json::from_str(&tool_definitions()).unwrap();
        let defs = defs.as_array().unwrap();
        assert_eq!(defs.len(), 42);
        assert!(defs.iter().any(|tool| tool["name"] == "build_interaction"));
        assert!(defs.iter().any(|tool| tool["name"] == "morph_path"));
        let created: serde_json::Value = serde_json::from_str(
            &e.tool_json(
                "create_shape",
                r#"{"parentId":1,"kind":"rect","rect":[0,0,20,20]}"#,
                &[],
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(created["value"]["created"], serde_json::json!([2]));
        let png: serde_json::Value = serde_json::from_str(
            &e.tool_json("render_frame", r#"{"width":8,"height":8}"#, &[])
                .unwrap(),
        )
        .unwrap();
        assert_eq!(png["kind"], "png");
        assert!(png["base64"].as_str().unwrap().starts_with("iVBORw0KGgo"));
        assert_eq!(
            e.tool_json("validate", &"x".repeat(1024 * 1024 + 1), &[])
                .unwrap_err()
                .code(),
            "badQuery"
        );
    }

    #[test]
    fn command_schema_is_json() {
        let text = command_schema();
        assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
        assert!(text.contains("\"keyed\""));
    }

    #[test]
    fn import_figma_reports() {
        let figma = r#"{"type":"RECTANGLE","name":"Card","x":10,"y":20,"width":100,"height":40,"cornerRadius":8,"fills":[{"type":"SOLID","color":{"r":0.2,"g":0.5,"b":1.0,"a":1.0}}]}"#;
        let mut e = WasmEditor::new();
        let out: serde_json::Value =
            serde_json::from_str(&e.import_figma_json(figma, "Card", 0.0, 0.0).unwrap()).unwrap();
        assert_eq!(out["id"], 2);
        assert_eq!(out["report"]["nodes"], 1);
        assert_eq!(
            e.import_figma_json("{bad", "Card", 0.0, 0.0)
                .unwrap_err()
                .code(),
            "badFigma"
        );
    }

    #[test]
    fn import_psd_reports_bad_files() {
        let error = WasmEditor::new().import_psd_json(b"nope", "Hero");
        assert_eq!(error.unwrap_err().code(), "badPsd");
    }

    #[test]
    fn import_svg_reports() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect x="10" y="10" width="20" height="10" fill="#ff0000"/></svg>"##;
        let mut e = WasmEditor::new();
        let out: serde_json::Value =
            serde_json::from_str(&e.import_svg_json(svg, "Test", 0.0, 0.0).unwrap()).unwrap();
        let want = r#"{"id":2,"report":{"width":100.0,"height":50.0,"paths":1,"skipped":{}}}"#;
        assert_eq!(
            out,
            serde_json::from_str::<serde_json::Value>(want).unwrap()
        );
        assert_eq!(
            e.import_svg_json("<svg", "Test", 0.0, 0.0)
                .unwrap_err()
                .code(),
            "badSvg"
        );
    }

    #[test]
    fn editor_block_text() {
        let mut e = WasmEditor::new();
        assert_eq!(e.editor_block(), "null");
        e.set_editor_block_json(r#"{"version":1}"#).unwrap();
        assert_eq!(e.editor_block(), r#"{"version":1}"#);
        assert!(matches!(
            e.set_editor_block_json("[1"),
            Err(EditError::BadEditorBlock)
        ));
    }

    #[test]
    fn play_round_trip() {
        let mut e = WasmEditor::open_inner(BUTTON).unwrap();
        e.play_start_json(58).unwrap();
        assert!(e.playing());
        assert!(e.play_draw_json().unwrap() > 0);
        assert_eq!(e.play_events_json().unwrap(), "[]");
        assert_eq!(e.play_current_states_json().unwrap(), "[65]");
        let err = e.play_start_json(2).unwrap_err();
        let j: serde_json::Value = serde_json::from_str(&error_json(&err)).unwrap();
        assert_eq!(j["code"], "notStateMachine");
    }

    #[test]
    fn dirty_mask_tracks_incremental_edits() {
        let mut e = WasmEditor::new();
        assert_ne!(e.dirty_mask(), 0);
        e.clear_dirty_mask();
        assert_eq!(e.dirty_mask(), 0);
        e.apply_json(r#"[{"op":"set","id":1,"key":"name","value":"Main"}]"#)
            .unwrap();
        assert_eq!(
            e.dirty_mask(),
            vbie_editor_core::DIRTY_TREE | vbie_editor_core::DIRTY_PROPS
        );
    }
}
