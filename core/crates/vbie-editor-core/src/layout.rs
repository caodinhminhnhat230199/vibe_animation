//! Read-only query helper for node/artboard Auto Layout metadata (format 1.8).

use serde_json::{Value as Json, json};
use vbie_format::{Object, Value};
use vbie_schema::{
    LayoutAlign, LayoutAlignSelf, LayoutDirection, LayoutJustify, LayoutSizingMode, props, types,
};

use crate::resolve::existing;
use crate::{EditDocument, EditError};

fn float_prop(o: &Object, key: u16, default: f32) -> f32 {
    match o.get(key) {
        Some(Value::Float(v)) => *v,
        _ => default,
    }
}

pub(crate) fn layout_info(doc: &EditDocument, id: u32) -> Result<Json, EditError> {
    existing(doc, id)?;
    let objs = &doc.document().objects;

    let container = objs
        .iter()
        .find(|o| o.type_key == types::LAYOUT_CONTAINER && o.parent_id() == Some(id))
        .map(|c| {
            let dir = match LayoutDirection::from_u32(c.uint(props::DIRECTION)) {
                Some(LayoutDirection::Column) => "column",
                _ => "row",
            };
            let align = match LayoutAlign::from_u32(c.uint(props::ALIGN_ITEMS)) {
                Some(LayoutAlign::Center) => "center",
                Some(LayoutAlign::End) => "end",
                Some(LayoutAlign::Stretch) => "stretch",
                _ => "start",
            };
            let justify = match LayoutJustify::from_u32(c.uint(props::JUSTIFY_CONTENT)) {
                Some(LayoutJustify::Center) => "center",
                Some(LayoutJustify::End) => "end",
                Some(LayoutJustify::SpaceBetween) => "spaceBetween",
                Some(LayoutJustify::SpaceAround) => "spaceAround",
                Some(LayoutJustify::SpaceEvenly) => "spaceEvenly",
                _ => "start",
            };
            json!({
                "id": c.id(),
                "direction": dir,
                "gap": float_prop(c, props::GAP, 0.0),
                "padTop": float_prop(c, props::PAD_TOP, 0.0),
                "padRight": float_prop(c, props::PAD_RIGHT, 0.0),
                "padBottom": float_prop(c, props::PAD_BOTTOM, 0.0),
                "padLeft": float_prop(c, props::PAD_LEFT, 0.0),
                "alignItems": align,
                "justifyContent": justify,
                "layoutWrap": matches!(c.get(props::LAYOUT_WRAP), Some(Value::Bool(true))),
            })
        });

    let sizing_mode = |v: u32| match LayoutSizingMode::from_u32(v) {
        Some(LayoutSizingMode::Hug) => "hug",
        Some(LayoutSizingMode::Fill) => "fill",
        _ => "fixed",
    };

    let sizing = objs
        .iter()
        .find(|o| o.type_key == types::LAYOUT_SIZING && o.parent_id() == Some(id))
        .map(|s| {
            let align_self = match LayoutAlignSelf::from_u32(s.uint(props::ALIGN_SELF)) {
                Some(LayoutAlignSelf::Start) => "start",
                Some(LayoutAlignSelf::Center) => "center",
                Some(LayoutAlignSelf::End) => "end",
                Some(LayoutAlignSelf::Stretch) => "stretch",
                _ => "auto",
            };
            json!({
                "id": s.id(),
                "widthMode": sizing_mode(s.uint(props::WIDTH_MODE)),
                "heightMode": sizing_mode(s.uint(props::HEIGHT_MODE)),
                "minWidth": float_prop(s, props::MIN_WIDTH, 0.0),
                "maxWidth": float_prop(s, props::MAX_WIDTH, 0.0),
                "minHeight": float_prop(s, props::MIN_HEIGHT, 0.0),
                "maxHeight": float_prop(s, props::MAX_HEIGHT, 0.0),
                "flexGrow": float_prop(s, props::FLEX_GROW, 0.0),
                "alignSelf": align_self,
            })
        });

    Ok(json!({
        "container": container,
        "sizing": sizing,
    }))
}
