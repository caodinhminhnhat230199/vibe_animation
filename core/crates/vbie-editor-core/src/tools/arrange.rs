//! `arrange_nodes` flips layers and changes their stacking order, and `copy_style` gives layers the
//! look of another one, as the editor's Arrange menu and Copy style do. One undo step each.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_format::Value;
use vbie_schema::{props, types};

use crate::doc::EditDocument;
use crate::query::{active_artboard, is_node};
use crate::{EditError, Editor};

use super::layout::{measure_boxes, union_box};
use super::surface::bad;
use super::{ToolResult, apply_all, args};

const MAX_IDS: usize = 256;
/// Objects one `copy_style` may create.
const MAX_COPIED: usize = 20_000;
/// What a flip changes on a layer.
const PLACING: [u16; 5] = [
    props::X,
    props::Y,
    props::ROTATION,
    props::SCALE_X,
    props::SCALE_Y,
];
const EFFECTS: [u16; 5] = [
    types::DROP_SHADOW,
    types::INNER_SHADOW,
    types::LAYER_BLUR,
    types::OUTER_GLOW,
    types::BACKGROUND_BLUR,
];

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum Action {
    FlipHorizontal,
    FlipVertical,
    BringToFront,
    SendToBack,
    BringForward,
    SendBackward,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArrangeArgs {
    ids: Vec<u32>,
    action: Action,
    /// Where the mirror stands: x for a horizontal flip, y for a vertical one; the middle by default.
    axis: Option<f32>,
}

/// The type of layer `id`; an error for anything that is not a layer.
fn layer(doc: &EditDocument, id: u32) -> Result<u16, EditError> {
    let object = doc.get(id).ok_or(EditError::UnknownId(id))?;
    if is_node(object) {
        Ok(object.type_key)
    } else {
        Err(bad(&format!("object {id} is not a layer")))
    }
}

fn checked(doc: &EditDocument, ids: &[u32]) -> Result<HashSet<u32>, EditError> {
    if ids.is_empty() || ids.len() > MAX_IDS {
        return Err(bad(&format!("give 1 to {MAX_IDS} layer ids")));
    }
    for &id in ids {
        layer(doc, id)?;
    }
    Ok(ids.iter().copied().collect())
}

/// The layers among the children of `parent`, bottom first: what the index of `place` counts.
fn layers(doc: &EditDocument, parent: u32) -> Vec<u32> {
    let mut out = doc.children(Some(parent));
    out.retain(|&id| doc.get(id).is_some_and(is_node));
    out
}

// ponytail: one `place` per layer; 256 scattered layers among 3000 take seconds, one batch per parent if that matters.
/// Moves each of `ids` one slot up or down; those already against the end stay.
fn step(parent: u32, mut order: Vec<u32>, ids: &HashSet<u32>, up: bool) -> Vec<Json> {
    let mut commands = Vec::new();
    // From the end they move towards, so a run of layers moves as one.
    let mut turn = order.clone();
    if up {
        turn.reverse();
    }
    for id in turn.into_iter().filter(|id| ids.contains(id)) {
        let Some(at) = order.iter().position(|&o| o == id) else {
            continue;
        };
        let to = if up { Some(at + 1) } else { at.checked_sub(1) };
        let Some(to) = to.filter(|&to| order.get(to).is_some_and(|o| !ids.contains(o))) else {
            continue;
        };
        order.swap(at, to);
        commands.push(json!({"op": "place", "ids": [id], "parentId": parent, "index": to}));
    }
    commands
}

/// Whether an animation keys where `id` stands, how it is turned or how large it is.
fn is_placed_by_keys(doc: &EditDocument, id: u32) -> bool {
    doc.document().objects.iter().any(|o| {
        o.type_key == types::KEYED_PROPERTY
            && o.reference(props::OBJECT_ID) == Some(id)
            && PLACING
                .iter()
                .any(|&key| o.get(props::PROPERTY) == Some(&Value::Uint(key.into())))
    })
}

pub(super) fn arrange_nodes(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: ArrangeArgs = args(value)?;
    let ids = checked(&editor.doc, &input.ids)?;
    // A layer inside another one of them moves with it.
    let mut top: Vec<u32> = ids
        .iter()
        .copied()
        .filter(|&id| {
            !editor
                .doc
                .ancestors(id)
                .any(|a| a.id() != id && ids.contains(&a.id()))
        })
        .collect();
    top.sort_unstable();
    let set: HashSet<u32> = top.iter().copied().collect();
    let mut keyed: Vec<u32> = Vec::new();
    let commands = match input.action {
        Action::FlipHorizontal | Action::FlipVertical => {
            let board = active_artboard(&editor.doc).map(|b| b.id());
            for &id in &top {
                if editor.doc.ancestors(id).last().map(|o| o.id()) != board {
                    return Err(bad(&format!(
                        "layer {id} is not on the open artboard; its flip cannot be measured"
                    )));
                }
            }
            if !input.axis.unwrap_or(0.0).is_finite() {
                return Err(bad("axis must be finite"));
            }
            let boxes = measure_boxes(editor, &top, None, 0.0)?;
            let [x0, y0, x1, y1] = boxes
                .iter()
                .fold(None, |all, &(_, b)| Some(union_box(all, b)))
                .ok_or_else(|| bad("these layers have nothing to flip"))?;
            keyed = top
                .iter()
                .copied()
                .filter(|&id| is_placed_by_keys(&editor.doc, id))
                .collect();
            let twice = |from: f32, to: f32| input.axis.map_or(from + to, |axis| axis * 2.0);
            let matrix = match input.action {
                Action::FlipHorizontal => [-1.0, 0.0, 0.0, 1.0, twice(x0, x1), 0.0],
                _ => [1.0, 0.0, 0.0, -1.0, 0.0, twice(y0, y1)],
            };
            vec![json!({"op": "transform", "ids": top, "matrix": matrix})]
        }
        action => {
            let mut parents: Vec<u32> = top
                .iter()
                .filter_map(|&id| editor.doc.get(id)?.parent_id())
                .collect();
            parents.sort_unstable();
            parents.dedup();
            parents
                .into_iter()
                .flat_map(|parent| {
                    let order = layers(&editor.doc, parent);
                    let own: Vec<u32> = order.iter().copied().filter(|i| set.contains(i)).collect();
                    match action {
                        Action::BringForward => step(parent, order, &set, true),
                        Action::SendBackward => step(parent, order, &set, false),
                        Action::SendToBack => {
                            vec![json!({"op": "place", "ids": own, "parentId": parent, "index": 0})]
                        }
                        _ => vec![json!({"op": "place", "ids": own, "parentId": parent})],
                    }
                })
                .collect()
        }
    };
    apply_all(editor, commands)?;
    let mut out = json!({"arranged": top.len()});
    if !keyed.is_empty() {
        out["warning"] = json!(format!(
            "Layers {keyed:?} have x, y, rotation or scale keys, which still hold the values from before the flip and win in playback. Undo it by flipping again, put each in a group and flip the group instead."
        ));
    }
    Ok(ToolResult::Json(out))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StyleArgs {
    source_id: u32,
    target_ids: Vec<u32>,
}

/// `id` and what is below it as a `create` object, without ids.
fn fresh(editor: &Editor, id: u32) -> Option<Json> {
    fn strip(object: &mut Json) {
        if let Some(map) = object.as_object_mut() {
            map.remove("id");
            if let Some(children) = map.get_mut("children").and_then(Json::as_array_mut) {
                children.iter_mut().for_each(strip);
            }
        }
    }
    let mut out = serde_json::to_value(crate::clip::subtree(&editor.doc, id)?).ok()?;
    strip(&mut out);
    Some(out)
}

/// `object` and everything in it.
fn count(object: &Json) -> usize {
    1 + object["children"]
        .as_array()
        .map_or(0, |children| children.iter().map(count).sum())
}

/// The color of the first solid fill among `paints`.
fn solid(paints: &[Json]) -> Option<Json> {
    let fill = paints.iter().find(|p| p["type"] == "Fill")?;
    let color = fill["children"]
        .as_array()?
        .iter()
        .find(|c| c["type"] == "SolidColor")?;
    Some(color["props"]["color"].clone()).filter(Json::is_string)
}

pub(super) fn copy_style(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: StyleArgs = args(value)?;
    let source = layer(&editor.doc, input.source_id)?;
    let targets = checked(&editor.doc, &input.target_ids)?;
    let doc = &editor.doc;
    let of = |id: u32, keys: &[u16]| -> Vec<u32> {
        let mut out = doc.children(Some(id));
        out.retain(|&c| doc.get(c).is_some_and(|o| keys.contains(&o.type_key)));
        out
    };
    let paint_keys = [types::FILL, types::STROKE];
    let take = |keys: &[u16]| -> Vec<Json> {
        of(input.source_id, keys)
            .into_iter()
            .filter_map(|id| fresh(editor, id))
            .collect()
    };
    let effects = take(&EFFECTS);
    let paints = match source {
        types::SHAPE => take(&paint_keys),
        types::TEXT => of(input.source_id, &[types::TEXT_RUN])
            .first()
            .and_then(|&run| fresh(editor, run))
            .map(|run| {
                let color = &run["props"]["color"];
                let color = if color.is_string() { color.clone() } else { json!("#FF000000") };
                vec![json!({"type": "Fill", "children": [{"type": "SolidColor", "props": {"color": color}}]})]
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let size = effects.iter().chain(&paints).map(count).sum::<usize>();
    if size * targets.len() > MAX_COPIED {
        return Err(bad(
            "this style is too detailed for so many layers; copy it to fewer at a time",
        ));
    }
    let mut commands = Vec::new();
    let mut ordered: Vec<u32> = targets
        .into_iter()
        .filter(|&id| id != input.source_id)
        .collect();
    ordered.sort_unstable();
    for &id in &ordered {
        let kind = layer(doc, id)?;
        if kind == types::COMPONENT_INSTANCE {
            return Err(bad(&format!("component {id} takes no style of its own")));
        }
        let mut old = of(id, &EFFECTS);
        let mut new: Vec<&Json> = effects.iter().collect();
        if kind == types::SHAPE && matches!(source, types::SHAPE | types::TEXT) {
            old.extend(of(id, &paint_keys));
            new.extend(&paints);
        }
        commands.extend(old.iter().map(|old| json!({"op": "delete", "id": old})));
        for object in new {
            let mut object = object.clone();
            object["parentId"] = json!(id);
            commands.push(json!({"op": "create", "object": object}));
        }
        if let (types::TEXT, Some(color)) = (kind, solid(&paints)) {
            commands.extend(
                of(id, &[types::TEXT_RUN])
                    .iter()
                    .map(|run| json!({"op": "set", "id": run, "key": "color", "value": color})),
            );
        }
    }
    apply_all(editor, commands)?;
    Ok(ToolResult::Json(json!({"styled": ordered.len()})))
}
