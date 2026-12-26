//! Text commands and queries: `addFont`, `addText`, `fonts`, and `text`.

use crate::compound::{Expansion, flatten, next_name, node};
use crate::props::posed_json;
use crate::query::value_json;
use crate::resolve::existing;
use crate::value::parse_value;
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use vbie_format::{Object, Value};
use vbie_runtime::Instance;
use vbie_runtime::text::{FontData, MAX_FONT_BYTES};
use vbie_schema::{prop_def, props, types};

pub(crate) fn add_font(
    doc: &EditDocument,
    name: Option<&str>,
    bytes_b64: &str,
) -> Result<Expansion, EditError> {
    if bytes_b64.len() > MAX_FONT_BYTES.div_ceil(3) * 4 {
        return Err(EditError::BadCommand("font exceeds maximum size".into()));
    }
    let Some(bytes_def) = prop_def(props::BYTES) else {
        return Err(EditError::BadCommand("font bytes schema missing".into()));
    };
    let parsed = parse_value(bytes_def, &Json::String(bytes_b64.to_owned()))
        .map_err(|_| EditError::BadCommand("invalid font data".into()))?;
    let Value::Bytes(raw) = parsed else {
        return Err(EditError::BadCommand("invalid font data".into()));
    };
    if FontData::parse(&raw).is_none() {
        return Err(EditError::BadCommand("invalid font data".into()));
    }
    let font_name = name
        .filter(|s| !s.is_empty())
        .map_or_else(|| next_name(doc, "Font"), str::to_owned);
    let font = node(
        "FontAsset",
        json!({ "name": font_name, "bytes": bytes_b64 }),
        Vec::new(),
    );
    flatten(doc, &font, None)
}

#[expect(clippy::too_many_arguments)]
pub(crate) fn add_text(
    doc: &EditDocument,
    parent_id: u32,
    rect: [f32; 4],
    text: Option<&str>,
    font_id: Option<u32>,
    font_size: Option<f32>,
    color: Option<&str>,
    index: Option<usize>,
) -> Result<Expansion, EditError> {
    let [x, y, w, h] = rect.map(f64::from);
    let box4 = [x + w / 2.0, y + h / 2.0, w.abs(), h.abs()].map(|v| v as f32);
    if !box4.iter().all(|v| v.is_finite()) {
        return Err(EditError::NonFinite { key: "rect" });
    }
    let [cx, cy, w, h] = box4;
    let resolved_font = match font_id {
        Some(fid) => {
            if existing(doc, fid)?.type_key != types::FONT_ASSET {
                return Err(EditError::BadCommand(format!(
                    "object {fid} is not a FontAsset"
                )));
            }
            Some(fid)
        }
        None => doc
            .document()
            .objects
            .iter()
            .find(|o| o.type_key == types::FONT_ASSET)
            .map(Object::id),
    };
    let size = match font_size {
        Some(s) if !s.is_finite() => return Err(EditError::NonFinite { key: "fontSize" }),
        Some(s) if s <= 0.0 => {
            return Err(EditError::BadCommand("fontSize must be positive".into()));
        }
        Some(s) => s,
        None => 24.0,
    };
    let mut run_props = Map::new();
    run_props.insert("name".into(), json!("run1"));
    run_props.insert("text".into(), json!(text.unwrap_or("Text")));
    run_props.insert("fontSize".into(), json!(size));
    run_props.insert("color".into(), json!(color.unwrap_or("#FF111827")));
    if let Some(fid) = resolved_font {
        run_props.insert("fontId".into(), json!(fid));
    }
    let run = node("TextRun", Json::Object(run_props), Vec::new());
    let mut text_obj = node(
        "Text",
        json!({
            "name": next_name(doc, "Text"),
            "x": cx,
            "y": cy,
            "width": w,
            "height": h,
            "align": "left",
            "wrap": "wrap",
            "overflow": "visible",
            "lineHeight": 1.2,
            "letterSpacing": 0.0
        }),
        vec![run],
    );
    text_obj.parent_id = Some(parent_id);
    flatten(doc, &text_obj, index)
}

pub(crate) fn fonts(doc: &EditDocument) -> Json {
    let list: Vec<Json> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::FONT_ASSET)
        .map(|o| {
            let byte_len = match o.get(props::BYTES) {
                Some(Value::Bytes(b)) => b.len(),
                _ => 0,
            };
            json!({
                "id": o.id(),
                "name": value_json(o, props::NAME),
                "byteLength": byte_len,
            })
        })
        .collect();
    Json::Array(list)
}

pub(crate) fn text(
    doc: &EditDocument,
    id: u32,
    inst: Option<&Instance>,
) -> Result<Json, EditError> {
    let o = existing(doc, id)?;
    if o.type_key != types::TEXT {
        return Err(EditError::BadQuery(format!("object {id} is not a Text")));
    }
    let runs: Vec<Json> = crate::inspect::kids(doc, id, &[types::TEXT_RUN])
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id(),
                "name": value_json(r, props::NAME),
                "text": value_json(r, props::TEXT),
                "fontId": value_json(r, props::FONT_ID),
                "fontSize": posed_json(r, props::FONT_SIZE, inst),
                "color": posed_json(r, props::COLOR, inst),
            })
        })
        .collect();
    Ok(json!({
        "id": o.id(),
        "name": value_json(o, props::NAME),
        "width": posed_json(o, props::WIDTH, inst),
        "height": posed_json(o, props::HEIGHT, inst),
        "align": value_json(o, props::ALIGN),
        "wrap": value_json(o, props::WRAP),
        "overflow": value_json(o, props::OVERFLOW),
        "lineHeight": posed_json(o, props::LINE_HEIGHT, inst),
        "letterSpacing": posed_json(o, props::LETTER_SPACING, inst),
        "blendMode": value_json(o, props::BLEND_MODE),
        "textPathId": o.reference(props::TEXT_PATH_ID),
        "textPathOffset": posed_json(o, props::TEXT_PATH_OFFSET, inst),
        "runs": runs,
    }))
}
