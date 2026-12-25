//! Multi-artboard creation and document asset/swatch aggregation queries (`E-19`).

use crate::command::{Command, Key, NewObject};
use crate::compound::Expansion;
use crate::doc::float_or_default as float;
use crate::resolve::existing;
use crate::sm_query::{board_of_machine, kids_by_parent};
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, HashMap};
use vbie_format::{Object, Value};
use vbie_schema::{props, types};

const MAX_ARTBOARD_DIM: f32 = 16_384.0;

/// Expands `Command::AddArtboard { name, width, height }` into a single root `Artboard` creation.
pub(crate) fn add_artboard(
    doc: &EditDocument,
    name: Option<&str>,
    width: f32,
    height: f32,
) -> Result<Expansion, EditError> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err(EditError::BadCommand(
            "artboard width and height must be finite and positive".into(),
        ));
    }
    if width > MAX_ARTBOARD_DIM || height > MAX_ARTBOARD_DIM {
        return Err(EditError::BadCommand(format!(
            "artboard dimensions must not exceed {MAX_ARTBOARD_DIM}"
        )));
    }
    let existing_count = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::ARTBOARD)
        .count();
    let label = name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| format!("Artboard {}", existing_count + 1), str::to_owned);

    let id = doc.next_id();
    let mut map = Map::new();
    map.insert("name".into(), json!(label));
    map.insert("width".into(), json!(width));
    map.insert("height".into(), json!(height));

    let obj = NewObject {
        type_name: Key::Name("Artboard".into()),
        id: Some(id),
        parent_id: None,
        props: map,
        children: Vec::new(),
    };
    Ok(Expansion {
        cmds: vec![Command::Create {
            object: obj,
            index: None,
        }],
        roots: vec![id],
    })
}

/// What `Command::DeleteArtboard` deletes: the artboard and the machines and animations that belong to it.
/// Left behind, those would belong to no artboard and show on every one.
pub(crate) fn with_owned(doc: &EditDocument, id: u32) -> Result<Vec<u32>, EditError> {
    let objects = &doc.document().objects;
    if existing(doc, id)?.type_key != types::ARTBOARD {
        return Err(EditError::BadCommand(format!(
            "object {id} is not an Artboard"
        )));
    }
    let of_type = |key: u16| {
        let own = objects.iter().filter(move |o| o.type_key == key);
        own.map(Object::id)
    };
    if of_type(types::ARTBOARD).count() < 2 {
        return Err(EditError::BadCommand(
            "the last artboard cannot be deleted".into(),
        ));
    }
    let boards = animation_boards(doc);
    let kids = kids_by_parent(doc);
    let machines = of_type(types::STATE_MACHINE)
        .filter(|&sm| board_of_machine(doc, sm, &kids, &boards) == Some(id));
    let animations = of_type(types::ANIMATION).filter(|a| boards.get(a) == Some(&id));
    Ok(machines.chain(animations).chain([id]).collect())
}

/// `board_of_animation` for every animation with one, in a single pass.
pub(crate) fn animation_boards(doc: &EditDocument) -> HashMap<u32, u32> {
    let mut boards = HashMap::new();
    for kp in &doc.document().objects {
        if kp.type_key == types::KEYED_PROPERTY
            && let Some(animation) = kp.parent_id()
            && !boards.contains_key(&animation)
            && let Some(board) = kp
                .reference(props::OBJECT_ID)
                .and_then(|t| board_of(doc, t))
        {
            boards.insert(animation, board);
        }
    }
    boards
}

/// Resolves the active artboard object (by `active_id` when present and valid, else first artboard)
/// along with its 0-based index among all artboards.
pub(crate) fn resolve_artboard(
    doc: &EditDocument,
    active_id: Option<u32>,
) -> Option<(usize, &Object)> {
    let boards: Vec<&Object> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::ARTBOARD)
        .collect();
    if let Some(id) = active_id
        && let Some(pos) = boards.iter().position(|b| b.id() == id)
    {
        return Some((pos, boards[pos]));
    }
    boards.first().copied().map(|b| (0, b))
}

/// The artboard whose objects the animation keys, as the runtime files it: its first key that resolves decides.
pub(crate) fn board_of_animation(doc: &EditDocument, id: u32) -> Option<u32> {
    let objects = &doc.document().objects;
    objects
        .iter()
        .filter(|o| o.type_key == types::KEYED_PROPERTY && o.parent_id() == Some(id))
        .filter_map(|kp| kp.reference(props::OBJECT_ID))
        .find_map(|target| board_of(doc, target))
}

/// The artboard that `id` is or sits on.
fn board_of(doc: &EditDocument, id: u32) -> Option<u32> {
    let mut chain = doc.get(id).into_iter().chain(doc.ancestors(id));
    chain
        .find(|o| o.type_key == types::ARTBOARD)
        .map(Object::id)
}

/// Whether something of `board` shows on the active artboard; what belongs to no artboard yet shows on each.
pub(crate) fn here(doc: &EditDocument, board: Option<u32>) -> bool {
    board.is_none() || board == crate::query::active_artboard(doc).map(Object::id)
}

/// `Query::Artboards`: every `Artboard` in file order with `active` flag.
pub(crate) fn artboards_json(doc: &EditDocument, active_id: Option<u32>) -> Json {
    let resolved = resolve_artboard(doc, active_id).map(|(_, b)| b.id());
    let list: Vec<Json> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::ARTBOARD)
        .map(|b| {
            let name = match b.get(props::NAME) {
                Some(Value::String(s)) => s.as_str(),
                _ => "",
            };
            json!({
                "id": b.id(),
                "name": name,
                "width": float(b, props::WIDTH),
                "height": float(b, props::HEIGHT),
                "active": Some(b.id()) == resolved,
            })
        })
        .collect();
    Json::Array(list)
}

/// `Query::Assets`: document color swatches (grouped by hex color), fonts, and images with usage counts.
pub(crate) fn assets_json(doc: &EditDocument) -> Json {
    let mut swatches: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut font_usage: HashMap<u32, usize> = HashMap::new();
    let mut image_usage: HashMap<u32, usize> = HashMap::new();

    for o in &doc.document().objects {
        if matches!(
            o.type_key,
            types::SOLID_COLOR | types::GRADIENT_STOP | types::TEXT_RUN
        ) && let Some(Value::Color(c)) = o.get(props::COLOR)
        {
            let hex = format!("#{c:08X}");
            swatches.entry(hex).or_default().push(o.id());
        }
        if o.type_key == types::TEXT_RUN
            && let Some(Value::Id(fid)) = o.get(props::FONT_ID)
        {
            *font_usage.entry(*fid).or_default() += 1;
        }
        if o.type_key == types::IMAGE
            && let Some(Value::Id(iid)) = o.get(props::ASSET_ID)
        {
            *image_usage.entry(*iid).or_default() += 1;
        }
    }

    let mut swatch_list: Vec<(String, Vec<u32>)> = swatches.into_iter().collect();
    swatch_list.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
    let swatch_json: Vec<Json> = swatch_list
        .into_iter()
        .map(|(color, ids)| json!({ "color": color, "count": ids.len(), "objectIds": ids }))
        .collect();

    let fonts: Vec<Json> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::FONT_ASSET)
        .map(|o| {
            let name = match o.get(props::NAME) {
                Some(Value::String(s)) => s.as_str(),
                _ => "",
            };
            let byte_len = match o.get(props::BYTES) {
                Some(Value::Bytes(b)) => b.len(),
                _ => 0,
            };
            json!({
                "id": o.id(),
                "name": name,
                "byteLength": byte_len,
                "usageCount": font_usage.get(&o.id()).copied().unwrap_or(0),
            })
        })
        .collect();

    let images: Vec<Json> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::IMAGE_ASSET)
        .map(|o| {
            let name = match o.get(props::NAME) {
                Some(Value::String(s)) => s.as_str(),
                _ => "",
            };
            let mime = match o.get(props::MIME) {
                Some(Value::Enum(0)) => "image/png",
                Some(Value::Enum(1)) => "image/jpeg",
                Some(Value::Enum(2)) => "image/webp",
                _ => "image/png",
            };
            let byte_len = match o.get(props::BYTES) {
                Some(Value::Bytes(b)) => b.len(),
                _ => 0,
            };
            json!({
                "id": o.id(),
                "name": name,
                "mime": mime,
                "byteLength": byte_len,
                "usageCount": image_usage.get(&o.id()).copied().unwrap_or(0),
            })
        })
        .collect();

    json!({
        "swatches": swatch_json,
        "fonts": fonts,
        "images": images,
    })
}
