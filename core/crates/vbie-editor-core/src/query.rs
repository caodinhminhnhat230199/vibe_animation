//! Read-only queries: the `Query` enum and `run`, plus tree and artboard; geometry
//! (bounds, hitTest, inRect) is in `measure.rs`, `props` in `props.rs`, `animations` in
//! `animations.rs`, `stateMachines` and `events` in `sm_query.rs`, `summary` in
//! `summary.rs`, and `shape`, `path` and `snapTargets` in `inspect.rs`.

use crate::doc::float_or_default as float;
use crate::measure::{Box4, bounds, hit, in_rect};
use crate::preview::Preview;
use crate::props::props_of;
use crate::resolve::existing;
use crate::{EditDocument, EditError};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::collections::{HashMap, HashSet};
use vbie_format::{Object, Value, value_to_json};
use vbie_runtime::Instance;
use vbie_schema::{DefaultValue, PropDef, prop_def, props, type_def, types};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "query", rename_all = "camelCase", deny_unknown_fields)]
pub enum Query {
    Tree,
    Artboard,
    /// Every Artboard in file order with active indicator.
    Artboards,
    /// Document swatches, fonts, and images with usage counts.
    Assets,
    // Geometry and props queries take an optional pose: `animation` (an Animation id)
    // and `time`, ignored without `animation` (Call 1).
    Props {
        ids: Vec<u32>,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    Bounds {
        ids: Vec<u32>,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    HitTest {
        x: f32,
        y: f32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
        #[serde(default)]
        tolerance: f32,
    },
    InRect {
        rect: [f32; 4],
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// The clip of the nodes, in artboard space (`copy`); see `clip.rs`.
    Copy {
        ids: Vec<u32>,
        #[serde(default, rename = "preserveKeyframes")]
        preserve_keyframes: bool,
    },
    /// Serializes selected property keyframes relative to their earliest timestamp.
    CopyKeyframes {
        ids: Vec<u32>,
    },
    /// A Shape's geometry, paints and effects (Call 11).
    Shape {
        id: u32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// The ids of every Shape with at least one geometry child, in file order.
    GeometryShapes,
    /// A Shape's world matrix and PointsPaths.
    Path {
        id: u32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// Artboard-space points along a Shape's outline, evenly spaced in the offset a Follow path constraint takes.
    PathSamples {
        id: u32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// Artboard-space positions of a Skin's vertices, in the order of the `rig` query.
    SkinPoints {
        id: u32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// A node's ordered v1.6 child effect stack.
    Effects {
        id: u32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// Every Animation with its KeyedProperties and keyframes (P2c Call 6); see `animations.rs`.
    Animations,
    /// Sampled artboard-space trajectory of `nodeId` across `animationId`.
    MotionPath {
        #[serde(rename = "animationId")]
        animation_id: u32,
        #[serde(rename = "nodeId")]
        node_id: u32,
        #[serde(default = "default_motion_samples")]
        samples: u32,
    },
    /// Every StateMachine with its inputs, layers and listeners; see `sm_query.rs`.
    StateMachines,
    /// Components and ComponentInstances across the document.
    Components,
    /// ViewModels, typed properties, and property bindings across the document.
    ViewModels,
    /// Auto Layout container and sizing configuration for one node or artboard.
    Layout {
        id: u32,
    },
    /// Every root Event in file order; see `sm_query.rs`.
    Events,
    /// Every FontAsset in file order (`{id, name, byteLength}`).
    Fonts,
    /// A Text node's properties and TextRun children, posed when animated.
    Text {
        id: u32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// The document as compact JSON for an LLM (P2c Call 14); see `summary.rs`.
    Summary,
    /// Scene nodes on the active artboard for the agent, with optional text filters.
    QueryNodes {
        #[serde(rename = "typeName", default)]
        type_name: Option<String>,
        #[serde(rename = "nameContains", default)]
        name_contains: Option<String>,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// Structural check on a clone, safe during an open draft transaction.
    Validate,
    /// Draw-list cost of one fresh posed frame.
    PerfReport {
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// Every Bone and Skin on the active artboard, posed when animated.
    Rig {
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// The artboard rect, then the AABB of each top-level node not in or above `exclude`.
    SnapTargets {
        exclude: Vec<u32>,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
}

impl Query {
    /// The pose the query asks for (Call 1); the base pose for the others (`copy` too).
    fn pose(&self) -> (Option<u32>, f32) {
        match *self {
            Query::Props {
                animation, time, ..
            }
            | Query::Bounds {
                animation, time, ..
            }
            | Query::HitTest {
                animation, time, ..
            }
            | Query::InRect {
                animation, time, ..
            }
            | Query::Shape {
                animation, time, ..
            }
            | Query::Path {
                animation, time, ..
            }
            | Query::PathSamples {
                animation, time, ..
            }
            | Query::SkinPoints {
                animation, time, ..
            }
            | Query::Effects {
                animation, time, ..
            }
            | Query::Text {
                animation, time, ..
            }
            | Query::Rig {
                animation, time, ..
            }
            | Query::QueryNodes {
                animation, time, ..
            }
            | Query::PerfReport {
                animation, time, ..
            }
            | Query::SnapTargets {
                animation, time, ..
            } => (animation, time),
            _ => (None, 0.0),
        }
    }
}

pub fn parse_query(json: &str) -> Result<Query, EditError> {
    serde_json::from_str(json).map_err(|e| EditError::BadQuery(e.to_string()))
}

fn default_motion_samples() -> u32 {
    32
}

/// Same cap as the runtime's scene builder: deeper nodes are never drawn.
pub(crate) const MAX_DEPTH: usize = 256;

pub(crate) fn run(
    doc: &EditDocument,
    preview: &mut Preview,
    q: &Query,
    clip_source: &str,
) -> Result<Json, EditError> {
    let d = doc.document();
    let (animation, time) = q.pose();
    let pose = preview.pose(doc, animation, time)?;
    let active_board =
        crate::artboard::resolve_artboard(doc, preview.artboard_id()).map(|(_, b)| b);
    Ok(match q {
        Query::Tree => active_board.map_or(Json::Null, |b| tree(&children(doc), b, 0)),
        Query::Artboard => active_board.map_or(Json::Null, |b| {
            json!({"id": b.id(), "name": name(b), "width": float(b, props::WIDTH),
                "height": float(b, props::HEIGHT)})
        }),
        Query::Artboards => crate::artboard::artboards_json(doc, preview.artboard_id()),
        Query::Assets => crate::artboard::assets_json(doc),
        Query::Props { ids, .. } => {
            let inst = animation.and_then(|_| preview.instance(d, pose));
            props_of(doc, ids, animation, inst.as_deref())?
        }
        Query::Bounds { ids, .. } => {
            for &id in ids {
                existing(doc, id)?;
            }
            let set: HashSet<u32> = ids.iter().copied().collect();
            preview.instance(d, pose).map_or(Json::Null, |inst| {
                let posed = animation.is_some().then_some(&*inst);
                bounds(
                    doc,
                    &inst.nodes(),
                    posed,
                    &set,
                    (ids.len() == 1).then(|| ids[0]),
                )
            })
        }
        Query::HitTest {
            x, y, tolerance, ..
        } => {
            let [_, _, w, h] = active_board.map_or([0.0; 4], board_box);
            let inside = (0.0..=w).contains(x) && (0.0..=h).contains(y);
            match preview.instance(d, pose) {
                Some(inst) if inside => {
                    let posed = animation.is_some().then_some(&*inst);
                    hit(doc, &inst.nodes(), posed, [*x, *y], *tolerance)
                        .map_or(Json::Null, |c| json!(c))
                }
                _ => Json::Null,
            }
        }
        Query::InRect { rect, .. } => {
            let board = active_board;
            match (board, preview.instance(d, pose)) {
                (Some(b), Some(inst)) => {
                    let posed = animation.is_some().then_some(&*inst);
                    json!(in_rect(doc, &inst.nodes(), posed, b, *rect))
                }
                _ => json!([]),
            }
        }
        Query::Shape { id, .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let nodes = inst.map(|i| i.nodes()).unwrap_or_default();
            // Floats and colors are reported posed only at an animation's pose.
            let posed = inst.filter(|_| animation.is_some());
            crate::inspect::shape(doc, &nodes, *id, posed)?
        }
        Query::GeometryShapes => crate::inspect::geometry_shapes(doc),
        Query::Path { id, .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let nodes = inst.map(|i| i.nodes()).unwrap_or_default();
            let posed = inst.filter(|_| animation.is_some());
            crate::inspect::path(doc, &nodes, *id, posed)?
        }
        Query::PathSamples { id, .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let nodes = inst.map(|i| i.nodes()).unwrap_or_default();
            crate::inspect::path_samples(doc, &nodes, *id)?
        }
        Query::SkinPoints { id, .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let nodes = inst.map(|i| i.nodes()).unwrap_or_default();
            let posed = inst.filter(|_| animation.is_some());
            crate::skin_points::skin_points(doc, &nodes, *id, posed)?
        }
        Query::Effects { id, .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let posed = inst.filter(|_| animation.is_some());
            crate::inspect::effects(doc, *id, posed)?
        }
        Query::SnapTargets { exclude, .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let nodes = inst.map(|i| i.nodes()).unwrap_or_default();
            let posed = inst.filter(|_| animation.is_some());
            crate::inspect::snap_targets(doc, &nodes, posed, exclude)
        }
        Query::Animations => crate::animations::animations(doc),
        Query::StateMachines => crate::sm_query::state_machines(doc),
        Query::Components => crate::viewmodel::components(doc, preview.artboard_id()),
        Query::ViewModels => crate::viewmodel::view_models(doc),
        Query::Layout { id } => crate::layout::layout_info(doc, *id)?,
        Query::Events => crate::sm_query::events(doc),
        Query::Fonts => crate::text::fonts(doc),
        Query::Text { id, .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let posed = inst.filter(|_| animation.is_some());
            crate::text::text(doc, *id, posed)?
        }
        Query::Rig { .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let nodes = inst.map(|i| i.nodes()).unwrap_or_default();
            let posed = inst.filter(|_| animation.is_some());
            crate::rig_query::rig(doc, &nodes, posed)
        }
        Query::Summary => crate::summary::summary(doc),
        Query::QueryNodes {
            type_name,
            name_contains,
            ..
        } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let nodes = inst.map(Instance::nodes).unwrap_or_default();
            crate::inspect_ai::query_nodes(
                doc,
                &nodes,
                inst,
                type_name.as_deref(),
                name_contains.as_deref(),
            )
        }
        Query::Validate => crate::inspect_ai::validate_document(doc),
        Query::PerfReport { .. } => crate::inspect_ai::perf_report(doc, preview, animation, time)?,
        Query::Copy {
            ids,
            preserve_keyframes,
        } => {
            let nodes = preview.instance(d, pose).map(|i| i.nodes());
            let (objects, keyframes) = crate::clip::copy_with_keyframes(
                doc,
                &nodes.unwrap_or_default(),
                ids,
                true,
                *preserve_keyframes,
            )?;
            let mut val =
                json!({"vbie": "nodes", "version": 1, "source": clip_source, "objects": objects});
            if *preserve_keyframes && !keyframes.is_empty() {
                val["keyframes"] = json!(keyframes);
            }
            val
        }
        Query::CopyKeyframes { ids } => crate::keyframe_edit::copy_keyframes(doc, ids)?,
        Query::MotionPath {
            animation_id,
            node_id,
            samples,
        } => crate::inspect::motion_path(doc, preview, *animation_id, *node_id, *samples)?,
    })
}

/// The artboard being edited, which new content, keys, rigs and listeners go to.
pub(crate) fn active_artboard(doc: &EditDocument) -> Option<&Object> {
    crate::artboard::resolve_artboard(doc, doc.active()).map(|(_, board)| board)
}

/// `[0, 0, width, height]`.
pub(crate) fn board_box(b: &Object) -> Box4 {
    [0.0, 0.0, float(b, props::WIDTH), float(b, props::HEIGHT)]
}

pub(crate) fn is_node(o: &Object) -> bool {
    matches!(
        o.type_key,
        types::GROUP
            | types::BONE
            | types::SHAPE
            | types::IMAGE
            | types::TEXT
            | types::COMPONENT_INSTANCE
    )
}

fn name(o: &Object) -> &str {
    match o.get(props::NAME) {
        Some(Value::String(s)) => s,
        _ => "",
    }
}

/// Node children per parent id, in file order.
fn children(doc: &EditDocument) -> HashMap<u32, Vec<&Object>> {
    let mut map: HashMap<u32, Vec<&Object>> = HashMap::new();
    for o in doc.document().objects.iter().filter(|o| is_node(o)) {
        if let Some(p) = o.parent_id() {
            map.entry(p).or_default().push(o);
        }
    }
    map
}

fn tree(kids: &HashMap<u32, Vec<&Object>>, o: &Object, depth: usize) -> Json {
    let children: Vec<Json> = match kids.get(&o.id()) {
        Some(list) if depth < MAX_DEPTH => list.iter().map(|c| tree(kids, c, depth + 1)).collect(),
        _ => Vec::new(),
    };
    let type_name = type_def(o.type_key).map_or("", |t| t.name);
    let mask = (o.type_key == types::SHAPE)
        .then(|| value_json(o, props::MASK_MODE))
        .and_then(|v| match v.as_str() {
            Some("alpha") => Some("alpha"),
            Some("luminance") => Some("luminance"),
            _ => None,
        });
    let mut node = json!({"id": o.id(), "type": type_name, "name": name(o), "children": children});
    if let (Some(m), Some(obj)) = (mask, node.as_object_mut()) {
        obj.insert("mask".to_owned(), Json::String(m.to_owned()));
    }
    if is_node(o)
        && float(o, props::OPACITY) <= 0.0
        && let Some(obj) = node.as_object_mut()
    {
        obj.insert("hidden".to_owned(), Json::Bool(true));
    }
    node
}

fn default_value(def: &PropDef) -> Option<Value> {
    Some(match def.default {
        DefaultValue::None => return None,
        DefaultValue::Uint(n) => Value::Uint(n),
        DefaultValue::Float(v) => Value::Float(v),
        DefaultValue::Color(c) => Value::Color(c),
        DefaultValue::String(s) => Value::String(s.to_owned()),
        DefaultValue::Bool(b) => Value::Bool(b),
        DefaultValue::Enum(n) => Value::Enum(n),
    })
}

pub(crate) fn to_json(def: &PropDef, v: &Value) -> Json {
    serde_json::from_str(&value_to_json(def, v)).unwrap_or_default()
}

/// `o`'s value for `key` as `props` reports it: stored, else the registry default, else null.
pub(crate) fn value_json(o: &Object, key: u16) -> Json {
    let Some(def) = prop_def(key) else {
        return Json::Null;
    };
    o.get(key)
        .cloned()
        .or_else(|| default_value(def))
        .map_or(Json::Null, |v| to_json(def, &v))
}

/// `[leaf, …, top-level]` up to (excluding) the artboard.
pub(crate) fn chain(doc: &EditDocument, id: u32) -> Vec<u32> {
    let up = doc.ancestors(id).take_while(|o| is_node(o)).take(MAX_DEPTH);
    std::iter::once(id).chain(up.map(Object::id)).collect()
}
