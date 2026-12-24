//! The `summary` query (P2c Call 14): the document as compact JSON for an LLM. Each
//! Artboard is a nested tree of its objects' stored properties, enums by name and floats
//! rounded to 3 decimals; animations list their keys as `[time, value, "<interp>"?]`
//! frames; image assets give their byte length, never base64; paths count their vertices
//! (`vertexCount`) instead of listing them. Orphans are omitted.

use crate::EditDocument;
use crate::artboard::{board_of_animation, here, resolve_artboard};
use crate::doc::float_or_default as float;
use crate::keyframe::{Interpolation, interpolation_of, is_keyframe};
use crate::query::{MAX_DEPTH, to_json, value_json};
use serde_json::{Map, Value as Json, json};
use std::collections::HashMap;
use vbie_format::{Object, Value};
use vbie_schema::{prop_def, props, type_def, types};

type Kids<'a> = HashMap<u32, Vec<&'a Object>>;

pub(crate) fn summary(doc: &EditDocument) -> Json {
    let objects = &doc.document().objects;
    let mut kids = Kids::new();
    for o in objects {
        if let Some(p) = o.parent_id() {
            kids.entry(p).or_default().push(o);
        }
    }
    let kids_of = |id: u32| kids.get(&id).map_or(&[][..], Vec::as_slice);
    let of_type = |t: u16| objects.iter().filter(move |o| o.type_key == t);
    let mut artboards: Vec<Json> = of_type(types::ARTBOARD)
        .map(|b| node(&kids, b, 0))
        .collect();
    if artboards.len() > 1
        && let Some((active, _)) = resolve_artboard(doc, doc.active())
    {
        artboards[active]["active"] = json!(true);
    }
    let shown = of_type(types::ANIMATION).filter(|a| here(doc, board_of_animation(doc, a.id())));
    let animations = shown.map(|a| {
        let keyed = kids_of(a.id()).iter();
        let keyed = keyed.filter(|o| o.type_key == types::KEYED_PROPERTY);
        let keys: Vec<Json> = keyed.map(|kp| keys(doc, kp, kids_of(kp.id()))).collect();
        let mut m = inline(a);
        m.insert("keys".into(), Json::Array(keys));
        Json::Object(m)
    });
    let mut out = json!({"artboards": artboards, "animations": animations.collect::<Vec<_>>()});
    let assets: Vec<Json> = of_type(types::IMAGE_ASSET)
        .map(|a| inline(a).into())
        .collect();
    if !assets.is_empty() {
        out["assets"] = Json::Array(assets);
    }
    let fonts: Vec<Json> = of_type(types::FONT_ASSET)
        .map(|f| inline(f).into())
        .collect();
    if !fonts.is_empty() {
        out["fonts"] = Json::Array(fonts);
    }
    let machines = crate::sm_query::state_machines(doc);
    if machines.as_array().is_some_and(|items| !items.is_empty()) {
        out["stateMachines"] = machines;
    }
    let events = crate::sm_query::events(doc);
    if events.as_array().is_some_and(|items| !items.is_empty()) {
        out["events"] = events;
    }
    out
}

/// `o`'s id and stored properties by name; its parent is implied by the nesting.
fn inline(o: &Object) -> Map<String, Json> {
    let mut m = Map::from_iter([("id".to_owned(), json!(o.id()))]);
    for p in &o.properties {
        let Some(def) = prop_def(p.key).filter(|_| p.key != props::ID) else {
            continue;
        };
        let v = match &p.value {
            _ if p.key == props::PARENT_ID => continue,
            Value::Float(f) => num(*f),
            Value::Bytes(b) => json!(b.len()),
            v => to_json(def, v),
        };
        m.insert(def.name.to_owned(), v);
    }
    m
}

fn node(kids: &Kids, o: &Object, depth: usize) -> Json {
    let mut m = inline(o);
    let type_name = type_def(o.type_key).map_or("", |t| t.name);
    m.insert("type".into(), json!(type_name));
    let list = kids.get(&o.id()).map_or(&[][..], Vec::as_slice);
    // A path's vertices are counted, not listed: traced artwork has thousands of them.
    let vertices = list
        .iter()
        .filter(|c| matches!(c.type_key, types::VERTEX | types::MESH_VERTEX))
        .count();
    if vertices > 0 {
        m.insert("vertexCount".into(), json!(vertices));
    }
    let children: Vec<Json> = match list {
        list if depth < MAX_DEPTH && !list.is_empty() => list
            .iter()
            .filter(|c| !matches!(c.type_key, types::VERTEX | types::MESH_VERTEX))
            .map(|c| node(kids, c, depth + 1))
            .collect(),
        _ => Vec::new(),
    };
    if !children.is_empty() {
        m.insert("children".into(), Json::Array(children));
    }
    Json::Object(m)
}

/// `{object, property, frames}` of a KeyedProperty, frames sorted by time.
fn keys(doc: &EditDocument, kp: &Object, kids: &[&Object]) -> Json {
    let mut frames: Vec<&Object> = kids.iter().copied().filter(|o| is_keyframe(o)).collect();
    frames.sort_by(|a, b| float(a, props::TIME).total_cmp(&float(b, props::TIME))); // stable
    let frames = frames.into_iter().map(|k| {
        let value = match k.type_key {
            types::KEYFRAME_COLOR => value_json(k, props::COLOR_VALUE),
            _ => num(float(k, props::VALUE)),
        };
        let mut frame = vec![num(float(k, props::TIME)), value];
        frame.extend(interp(interpolation_of(doc, k)).map(Json::String));
        Json::Array(frame)
    });
    json!({"object": kp.reference(props::OBJECT_ID), "property": value_json(kp, props::PROPERTY),
        "frames": frames.collect::<Vec<_>>()})
}

/// `hold`, `cubic(x1,y1,x2,y2)`, `elastic(amplitude,period,easing)` or
/// `spring(mass,stiffness,damping)`; `None` for linear. `interpolation_of` fills defaults.
fn interp(i: Interpolation) -> Option<String> {
    let n = |v: f32| num(v).to_string();
    let o = |v: Option<f32>| n(v.unwrap_or_default());
    Some(match i {
        Interpolation::Linear => return None,
        Interpolation::Hold => "hold".into(),
        Interpolation::Cubic { x1, y1, x2, y2 } => {
            format!("cubic({},{},{},{})", n(x1), n(y1), n(x2), n(y2))
        }
        Interpolation::Elastic {
            amplitude,
            period,
            easing,
        } => format!(
            "elastic({},{},{})",
            o(amplitude),
            o(period),
            easing.unwrap_or_default()
        ),
        Interpolation::Spring {
            mass,
            stiffness,
            damping,
            settle,
        } => {
            let settle = if settle == Some(true) { ",settle" } else { "" };
            format!(
                "spring({},{},{}{settle})",
                o(mass),
                o(stiffness),
                o(damping)
            )
        }
        Interpolation::Preset { name } => return interp(name.cubic()),
    })
}

/// `v` rounded to 3 decimals; an integer when whole, so `100.0` reads `100`.
fn num(v: f32) -> Json {
    let r = (f64::from(v) * 1000.0).round() / 1000.0 + 0.0;
    match r.fract() == 0.0 && r.abs() < 1e15 {
        true => json!(r as i64),
        false => json!(r),
    }
}
