//! Compound commands that `Editor::apply` expands into primitive ones (Calls 1–5): nested
//! `create`, `addShape`, `addPath`, `place` (`place.rs`), `group`/`ungroup`/`duplicate`
//! (`structure.rs`), `paste` (`clip.rs`), `setSize` (`size.rs`) and the animation
//! commands (`keyframe.rs`, `keyframe_edit.rs`).

use crate::command::{Command, Key, NewObject, ShapeKind, VertexIn};
use crate::transform::Base;
use crate::{EditDocument, EditError, clip, keyframe, keyframe_edit, sm_edit, sm_link, structure};
use serde_json::{Map, Value as Json, json};
use vbie_format::Value;
use vbie_runtime::{Instance, NodeView};
use vbie_schema::props;

/// Commands to apply in order (compound ones expand in turn, against the live document),
/// and the ids `created` reports.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Expansion {
    pub cmds: Vec<Command>,
    pub roots: Vec<u32>,
}

/// `None` for a primitive command. `nodes` are the posed preview nodes (`place`, `setSize`);
/// `base` reads local values (`setSize`); `clip_source` is the editor's (`paste` only).
pub(crate) fn expand(
    doc: &EditDocument,
    nodes: &[NodeView],
    cmd: &Command,
    clip_source: &str,
    base: Base,
    posed: Option<&Instance>,
) -> Result<Option<Expansion>, EditError> {
    Ok(Some(match cmd {
        Command::Create { object, index } if !object.children.is_empty() => {
            flatten(doc, object, *index)?
        }
        Command::AddShape {
            parent_id,
            kind,
            rect,
            index,
        } => add_shape(doc, *parent_id, *kind, *rect, *index)?,
        Command::AddPath {
            parent_id,
            vertices,
            closed,
            index,
        } => add_path(doc, *parent_id, vertices, *closed, *index)?,
        Command::AddFont { name, bytes } => crate::text::add_font(doc, name.as_deref(), bytes)?,
        Command::AddText {
            parent_id,
            rect,
            text,
            font_id,
            font_size,
            color,
            index,
        } => crate::text::add_text(
            doc,
            *parent_id,
            *rect,
            text.as_deref(),
            *font_id,
            *font_size,
            color.as_deref(),
            *index,
        )?,
        Command::AddBone {
            parent_id,
            x,
            y,
            bone_length,
            rotation,
            name,
            index,
        } => crate::rig::add_bone(
            doc,
            *parent_id,
            *x,
            *y,
            *bone_length,
            *rotation,
            name.as_deref(),
            *index,
        )?,
        Command::BindSkin { path_id, bone_ids } => {
            crate::rig::bind_skin(doc, nodes, *path_id, bone_ids)?
        }
        Command::SetVertexWeights { vertex_id, weights } => {
            crate::rig::set_vertex_weights(doc, *vertex_id, weights)?
        }
        Command::AddConstraint {
            parent_id,
            target_id,
            kind,
            strength,
        } => crate::constraints::add_constraint(doc, *parent_id, *target_id, *kind, *strength)?,
        Command::Group { ids } => structure::group(doc, ids)?,
        Command::Ungroup { ids } => structure::ungroup(doc, ids)?,
        Command::Duplicate {
            ids,
            preserve_keyframes,
        } => structure::duplicate(doc, ids, *preserve_keyframes)?,
        Command::BooleanOp { ids, kind } => crate::boolean_ops::boolean_op(doc, nodes, ids, *kind)?,
        Command::AddArtboard {
            name,
            width,
            height,
        } => crate::artboard::add_artboard(doc, name.as_deref(), *width, *height)?,
        Command::Paste {
            parent_id,
            objects,
            index,
            source,
            preserve_keyframes,
            keyframes,
        } => {
            let outside = !source.is_empty() && source == clip_source;
            clip::paste_with_options(
                doc,
                Some(nodes),
                objects,
                outside,
                keyframes,
                *preserve_keyframes,
                |_, n| (*parent_id, index.map(|i| i.saturating_add(n))),
            )?
        }
        Command::SetSize { ids, width, height } => {
            crate::size::expand(doc, nodes, ids, *width, *height, base, posed)?
        }
        Command::AddAnimation {
            name,
            duration,
            loop_mode,
            speed,
        } => keyframe::add_animation(
            doc,
            name.as_deref(),
            *duration,
            loop_mode.as_deref(),
            *speed,
        )?,
        Command::DeleteAnimation { id } => keyframe::delete_animation(doc, *id)?,
        Command::SetKeyframe {
            animation_id,
            id,
            key,
            time,
            value,
            ..
        } => keyframe::set_keyframe(doc, *animation_id, *id, key, *time, value)?,
        Command::DeleteKeyframe { ids } => keyframe::delete_keyframe(doc, ids)?,
        Command::MoveKeyframe { ids, delta } => keyframe_edit::move_keyframe(doc, ids, *delta)?,
        Command::ScaleKeyframes {
            ids,
            anchor,
            factor,
        } => keyframe_edit::scale_keyframes(doc, ids, *anchor, *factor)?,
        Command::SetInterpolation { ids, interpolation } => {
            keyframe_edit::set_interpolation(doc, ids, interpolation)?
        }
        Command::AddStateMachine { name } => sm_edit::add_state_machine(doc, name.as_deref())?,
        Command::AddLayer {
            state_machine_id,
            name,
        } => sm_edit::add_layer(doc, *state_machine_id, name.as_deref())?,
        Command::AddState {
            layer_id,
            kind,
            x,
            y,
            animation_id,
            input_id,
        } => sm_edit::add_state(doc, *layer_id, *kind, *x, *y, *animation_id, *input_id)?,
        Command::AddInput {
            state_machine_id,
            kind,
            name,
            value,
        } => sm_edit::add_input(
            doc,
            *state_machine_id,
            *kind,
            name.as_deref(),
            value.as_ref(),
        )?,
        Command::AddListener {
            state_machine_id,
            target_id,
            pointer_event,
            actions,
        } => sm_edit::add_listener(
            doc,
            *state_machine_id,
            *target_id,
            pointer_event.as_deref(),
            actions,
        )?,
        Command::AddListenerAction {
            listener_id,
            action,
        } => sm_edit::add_listener_action(doc, *listener_id, action)?,
        Command::AddEvent { name, payload } => {
            sm_edit::add_event(doc, name.as_deref(), payload.as_deref())?
        }
        Command::AddTransition {
            from_id,
            to_id,
            duration,
            exit_time,
            interruptible,
        } => sm_link::add_transition(doc, *from_id, *to_id, *duration, *exit_time, *interruptible)?,
        Command::AddCondition {
            transition_id,
            input_id,
            operator,
            value,
        } => sm_link::add_condition(doc, *transition_id, *input_id, operator.as_deref(), *value)?,
        Command::AddEventKey {
            animation_id,
            event_id,
            time,
        } => sm_link::add_event_key(doc, *animation_id, *event_id, *time)?,
        _ => return Ok(None),
    }))
}

/// `<base> N`, N = 1 + the largest `k` among objects named `<base> k` (Call 4). `k` is
/// ASCII digits only (`007` reads as 7; `+7` and ` 7` are not numbers).
pub(crate) fn next_name(doc: &EditDocument, base: &str) -> String {
    let taken = doc
        .document()
        .objects
        .iter()
        .filter_map(|o| match o.get(props::NAME) {
            Some(Value::String(s)) => {
                let k = s.strip_prefix(base)?.strip_prefix(' ')?;
                k.bytes()
                    .all(|b| b.is_ascii_digit())
                    .then(|| k.parse::<u64>().ok())?
            }
            _ => None,
        });
    format!("{base} {}", taken.max().unwrap_or(0).saturating_add(1))
}

/// A nested create as flat creates with explicit ids, depth-first in file order; an omitted
/// id is the next free id at that moment (Call 2).
pub(crate) fn flatten(
    doc: &EditDocument,
    root: &NewObject,
    index: Option<usize>,
) -> Result<Expansion, EditError> {
    fn walk(
        o: &NewObject,
        parent: Option<u32>,
        index: Option<usize>,
        next: &mut u32,
        cmds: &mut Vec<Command>,
    ) -> Result<u32, EditError> {
        let id = o.id.unwrap_or(*next);
        *next = (*next).max(id.saturating_add(1));
        let object = NewObject {
            type_name: o.type_name.clone(),
            id: Some(id),
            parent_id: parent,
            props: o.props.clone(),
            children: Vec::new(),
        };
        cmds.push(Command::Create { object, index });
        for child in &o.children {
            if child.parent_id.is_some() {
                return Err(EditError::BadCommand(
                    "a child object takes its parent from the tree".into(),
                ));
            }
            walk(child, Some(id), None, next, cmds)?;
        }
        Ok(id)
    }
    let mut cmds = Vec::new();
    let id = walk(root, root.parent_id, index, &mut doc.next_id(), &mut cmds)?;
    Ok(Expansion {
        cmds,
        roots: vec![id],
    })
}

pub(crate) fn node(type_name: &str, props: Json, children: Vec<NewObject>) -> NewObject {
    NewObject {
        type_name: Key::Name(type_name.into()),
        id: None,
        parent_id: None,
        props: match props {
            Json::Object(m) => m,
            _ => Map::new(),
        },
        children,
    }
}

/// A Shape at `(x, y)` in `parent`, named `<base> N`, holding `children`.
fn shape(
    doc: &EditDocument,
    parent: u32,
    base: &str,
    [x, y]: [f32; 2],
    children: Vec<NewObject>,
    index: Option<usize>,
) -> Result<Expansion, EditError> {
    let name = next_name(doc, base);
    let mut s = node("Shape", json!({"name": name, "x": x, "y": y}), children);
    s.parent_id = Some(parent);
    flatten(doc, &s, index)
}

fn paint(type_name: &str, props: Json, color: &str) -> NewObject {
    let solid = node("SolidColor", json!({ "color": color }), Vec::new());
    node(type_name, props, vec![solid])
}

fn add_shape(
    doc: &EditDocument,
    parent: u32,
    kind: ShapeKind,
    rect: [f32; 4],
    index: Option<usize>,
) -> Result<Expansion, EditError> {
    let [x, y, w, h] = rect.map(f64::from);
    let box4 = [x + w / 2.0, y + h / 2.0, w.abs(), h.abs()].map(|v| v as f32);
    if !box4.iter().all(|v| v.is_finite()) {
        return Err(EditError::NonFinite { key: "rect" });
    }
    let [cx, cy, w, h] = box4;
    let (type_name, base, geometry) = match kind {
        ShapeKind::Rect => ("Rect", "Rectangle", json!({"width": w, "height": h})),
        ShapeKind::Ellipse => ("Ellipse", "Ellipse", json!({"width": w, "height": h})),
        ShapeKind::Polygon => (
            "Polygon",
            "Polygon",
            json!({"width": w, "height": h, "points": 3}),
        ),
        ShapeKind::Star => (
            "Star",
            "Star",
            json!({"width": w, "height": h, "innerRadius": 0.382}),
        ),
    };
    let children = vec![
        node(type_name, geometry, Vec::new()),
        paint("Fill", json!({}), "#FFD9D9D9"),
    ];
    shape(doc, parent, base, [cx, cy], children, index)
}

fn add_path(
    doc: &EditDocument,
    parent: u32,
    vertices: &[VertexIn],
    closed: bool,
    index: Option<usize>,
) -> Result<Expansion, EditError> {
    if vertices.len() < 2 {
        return Err(EditError::BadCommand(
            "a path needs at least two vertices".into(),
        ));
    }
    let finite = |v: f64| {
        let v = v as f32;
        v.is_finite()
            .then_some(v)
            .ok_or(EditError::NonFinite { key: "vertices" })
    };
    let span = |f: fn(&VertexIn) -> f32| {
        let it = vertices.iter().map(|v| f64::from(f(v)));
        (it.clone().fold(f64::INFINITY, f64::min) + it.fold(f64::NEG_INFINITY, f64::max)) / 2.0
    };
    let (cx, cy) = (span(|v| v.x), span(|v| v.y));
    let mut kids = Vec::new();
    for v in vertices {
        let mut p = Map::new();
        p.insert("x".into(), json!(finite(f64::from(v.x) - cx)?));
        p.insert("y".into(), json!(finite(f64::from(v.y) - cy)?));
        let handles = [
            ("inX", v.in_x),
            ("inY", v.in_y),
            ("outX", v.out_x),
            ("outY", v.out_y),
        ];
        for (key, h) in handles.into_iter().filter(|(_, h)| *h != 0.0) {
            p.insert(key.into(), json!(finite(f64::from(h))?));
            p.insert("vertexKind".into(), json!("cubic"));
        }
        kids.push(node("Vertex", Json::Object(p), Vec::new()));
    }
    let path_props = if closed {
        json!({"closed": true})
    } else {
        json!({})
    };
    let children = vec![
        node("PointsPath", path_props, kids),
        paint("Stroke", json!({"thickness": 1}), "#FF000000"),
    ];
    shape(
        doc,
        parent,
        "Vector",
        [finite(cx)?, finite(cy)?],
        children,
        index,
    )
}
