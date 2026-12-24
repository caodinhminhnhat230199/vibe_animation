//! Rig constraint validation and `addConstraint` expansion.

use serde_json::{Map, Value as Json, json};
use vbie_format::{Object, Value};
use vbie_schema::{PropDef, TypeDef, props, types};

use crate::command::{ConstraintKind, DistanceMode};
use crate::compound::{Expansion, node};
use crate::inspect::kids;
use crate::query::active_artboard;
use crate::resolve::existing;
use crate::rig::in_active_artboard;
use crate::{EditDocument, EditError};

const MAX_IK_CHAIN: u32 = 16;

pub(crate) fn is_constraint(type_key: u16) -> bool {
    matches!(
        type_key,
        types::IKCONSTRAINT
            | types::TRANSFORM_CONSTRAINT
            | types::ROTATION_CONSTRAINT
            | types::SCALE_CONSTRAINT
            | types::DISTANCE_CONSTRAINT
            | types::FOLLOW_PATH_CONSTRAINT
    )
}

fn is_node(type_key: u16) -> bool {
    matches!(
        type_key,
        types::GROUP | types::BONE | types::SHAPE | types::IMAGE | types::TEXT
    )
}

fn has_geometry(doc: &EditDocument, shape_id: u32) -> bool {
    !kids(
        doc,
        shape_id,
        &[
            types::RECT,
            types::ELLIPSE,
            types::POLYGON,
            types::STAR,
            types::POINTS_PATH,
        ],
    )
    .is_empty()
}

fn check_finite(val: f32, key: &'static str) -> Result<(), EditError> {
    if !val.is_finite() {
        return Err(EditError::NonFinite { key });
    }
    Ok(())
}

fn check_strength(s: f32) -> Result<(), EditError> {
    check_finite(s, "strength")?;
    if !(0.0..=1.0).contains(&s) {
        return Err(EditError::BadCommand(
            "strength must be between 0 and 1".into(),
        ));
    }
    Ok(())
}

fn check_target(
    doc: &EditDocument,
    board_id: u32,
    parent_id: u32,
    target_id: u32,
    type_key: u16,
    chain_count: u32,
) -> Result<(), EditError> {
    let target = existing(doc, target_id)?;
    if !is_node(target.type_key) || !in_active_artboard(doc, target_id, board_id) {
        return Err(EditError::BadCommand(format!(
            "target {target_id} must be a node in the active artboard"
        )));
    }
    if target_id == parent_id {
        return Err(EditError::BadCommand(
            "constraint target cannot be the constrained node itself".into(),
        ));
    }
    if type_key == types::IKCONSTRAINT {
        let mut cur = Some(parent_id);
        let mut remaining = chain_count.clamp(1, MAX_IK_CHAIN);
        while let Some(id) = cur {
            let Some(o) = doc.get(id) else { break };
            if o.type_key != types::BONE {
                break;
            }
            if id == target_id {
                return Err(EditError::BadCommand(
                    "IK target cannot be inside the IK bone chain".into(),
                ));
            }
            remaining -= 1;
            if remaining == 0 {
                break;
            }
            cur = o.parent_id();
        }
    }
    if type_key == types::FOLLOW_PATH_CONSTRAINT
        && (target.type_key != types::SHAPE || !has_geometry(doc, target_id))
    {
        return Err(EditError::BadCommand(format!(
            "FollowPath target {target_id} must be a Shape with path geometry"
        )));
    }
    Ok(())
}

fn dist_mode_str(m: DistanceMode) -> &'static str {
    match m {
        DistanceMode::Limit => "limit",
        DistanceMode::Min => "min",
        DistanceMode::Max => "max",
    }
}

pub(crate) fn add_constraint(
    doc: &EditDocument,
    parent_id: u32,
    target_id: u32,
    kind: ConstraintKind,
    strength: Option<f32>,
) -> Result<Expansion, EditError> {
    let board_id = active_artboard(doc)
        .map(Object::id)
        .ok_or(EditError::NoArtboard)?;
    let parent = existing(doc, parent_id)?;
    if !is_node(parent.type_key) || !in_active_artboard(doc, parent_id, board_id) {
        return Err(EditError::BadCommand(format!(
            "object {parent_id} is not a node in the active artboard"
        )));
    }
    if let Some(s) = strength {
        check_strength(s)?;
    }

    let (type_name, type_key, chain_count, extra) = match kind {
        ConstraintKind::Ik {
            chain_count,
            invert_direction,
            pole_target_id,
        } => {
            if parent.type_key != types::BONE {
                return Err(EditError::WrongParent {
                    type_name: "IKConstraint",
                    expected: "Bone",
                });
            }
            let count = chain_count.unwrap_or(2);
            if !(1..=MAX_IK_CHAIN).contains(&count) {
                return Err(EditError::BadCommand(format!(
                    "chainCount must be between 1 and {MAX_IK_CHAIN}"
                )));
            }
            let mut m = Map::new();
            if let Some(c) = chain_count {
                m.insert("chainCount".into(), json!(c));
            }
            if let Some(inv) = invert_direction {
                m.insert("invertDirection".into(), json!(inv));
            }
            if let Some(pole_id) = pole_target_id {
                check_target(
                    doc,
                    board_id,
                    parent_id,
                    pole_id,
                    types::IKCONSTRAINT,
                    count,
                )?;
                m.insert("poleTargetId".into(), json!(pole_id));
            }
            ("IKConstraint", types::IKCONSTRAINT, count, m)
        }
        ConstraintKind::Transform {
            copy_x,
            copy_y,
            copy_rotation,
            copy_scale,
        } => {
            let mut m = Map::new();
            if let Some(v) = copy_x {
                m.insert("copyX".into(), json!(v));
            }
            if let Some(v) = copy_y {
                m.insert("copyY".into(), json!(v));
            }
            if let Some(v) = copy_rotation {
                m.insert("copyRotation".into(), json!(v));
            }
            if let Some(v) = copy_scale {
                m.insert("copyScale".into(), json!(v));
            }
            ("TransformConstraint", types::TRANSFORM_CONSTRAINT, 1, m)
        }
        ConstraintKind::Rotation { offset_angle } => {
            let mut m = Map::new();
            if let Some(a) = offset_angle {
                check_finite(a, "offsetAngle")?;
                m.insert("offsetAngle".into(), json!(a));
            }
            ("RotationConstraint", types::ROTATION_CONSTRAINT, 1, m)
        }
        ConstraintKind::Scale { copy_x, copy_y } => {
            let mut m = Map::new();
            if let Some(v) = copy_x {
                m.insert("copyX".into(), json!(v));
            }
            if let Some(v) = copy_y {
                m.insert("copyY".into(), json!(v));
            }
            ("ScaleConstraint", types::SCALE_CONSTRAINT, 1, m)
        }
        ConstraintKind::Distance {
            distance,
            distance_mode,
        } => {
            let mut m = Map::new();
            if let Some(d) = distance {
                check_finite(d, "distance")?;
                if d < 0.0 {
                    return Err(EditError::BadCommand(
                        "distance must be non-negative".into(),
                    ));
                }
                m.insert("distance".into(), json!(d));
            }
            if let Some(mode) = distance_mode {
                m.insert("distanceMode".into(), json!(dist_mode_str(mode)));
            }
            ("DistanceConstraint", types::DISTANCE_CONSTRAINT, 1, m)
        }
        ConstraintKind::FollowPath {
            path_offset,
            orient,
            offset_angle,
        } => {
            let mut m = Map::new();
            if let Some(p) = path_offset {
                check_finite(p, "pathOffset")?;
                m.insert("pathOffset".into(), json!(p));
            }
            if let Some(o) = orient {
                m.insert("orient".into(), json!(o));
            }
            if let Some(a) = offset_angle {
                check_finite(a, "offsetAngle")?;
                m.insert("offsetAngle".into(), json!(a));
            }
            ("FollowPathConstraint", types::FOLLOW_PATH_CONSTRAINT, 1, m)
        }
    };

    check_target(doc, board_id, parent_id, target_id, type_key, chain_count)?;

    let mut props_map = extra;
    props_map.insert("constraintTargetId".into(), json!(target_id));
    if let Some(s) = strength {
        props_map.insert("strength".into(), json!(s));
    }

    let id = doc.next_id();
    let mut obj = node(type_name, Json::Object(props_map), Vec::new());
    obj.id = Some(id);
    obj.parent_id = Some(parent_id);
    Ok(Expansion {
        cmds: vec![crate::Command::Create {
            object: obj,
            index: None,
        }],
        roots: vec![id],
    })
}

fn validate_existing_target(
    doc: &EditDocument,
    id: u32,
    type_key: u16,
    target_override: Option<u32>,
    chain_override: Option<u32>,
) -> Result<(), EditError> {
    let board_id = active_artboard(doc)
        .map(Object::id)
        .ok_or(EditError::NoArtboard)?;
    let obj = existing(doc, id)?;
    let Some(parent_id) = obj.parent_id() else {
        return Ok(());
    };
    let target_id = match target_override {
        Some(t) => t,
        None => match obj.get(props::CONSTRAINT_TARGET_ID) {
            Some(Value::Id(t) | Value::Uint(t)) => *t,
            _ => return Ok(()),
        },
    };
    let chain = chain_override
        .unwrap_or_else(|| obj.uint(props::CHAIN_COUNT))
        .clamp(1, MAX_IK_CHAIN);
    check_target(doc, board_id, parent_id, target_id, type_key, chain)
}

pub(crate) fn validate_set(
    doc: &EditDocument,
    id: u32,
    td: &TypeDef,
    def: &PropDef,
    value: &Value,
) -> Result<(), EditError> {
    if !is_constraint(td.key) {
        return Ok(());
    }
    match (def.key, value) {
        (props::STRENGTH, Value::Float(s)) => check_strength(*s),
        (props::CHAIN_COUNT, Value::Uint(c)) => {
            if !(1..=MAX_IK_CHAIN).contains(c) {
                return Err(EditError::BadCommand(format!(
                    "chainCount must be between 1 and {MAX_IK_CHAIN}"
                )));
            }
            validate_existing_target(doc, id, td.key, None, Some(*c))
        }
        (props::DISTANCE, Value::Float(d)) => {
            check_finite(*d, "distance")?;
            if *d < 0.0 {
                Err(EditError::BadCommand(
                    "distance must be non-negative".into(),
                ))
            } else {
                Ok(())
            }
        }
        (props::OFFSET_ANGLE, Value::Float(a)) => check_finite(*a, "offsetAngle"),
        (props::PATH_OFFSET, Value::Float(p)) => check_finite(*p, "pathOffset"),
        (props::CONSTRAINT_TARGET_ID, Value::Id(target_id))
        | (props::POLE_TARGET_ID, Value::Id(target_id)) => {
            validate_existing_target(doc, id, td.key, Some(*target_id), None)
        }
        _ => Ok(()),
    }
}

pub(crate) fn validate_unset(
    doc: &EditDocument,
    id: u32,
    td: &TypeDef,
    def: &PropDef,
) -> Result<(), EditError> {
    if td.key == types::IKCONSTRAINT && def.key == props::CHAIN_COUNT {
        // Reverting `chainCount` restores the schema default (2), so re-check IK chain exclusion.
        return validate_existing_target(doc, id, td.key, None, Some(2));
    }
    Ok(())
}
