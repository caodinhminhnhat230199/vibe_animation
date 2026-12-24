#![allow(clippy::unwrap_used)]

use std::f32::consts::FRAC_PI_2;

use serde_json::{Value, json};
use vbie_editor_core::{Command, ConstraintKind, DistanceMode, EditError, Editor, Query};
use vbie_format::{from_bytes, validate};

fn apply(e: &mut Editor, cmds: Value) -> Vec<u32> {
    let parsed: Vec<Command> = serde_json::from_value(cmds).unwrap();
    e.apply(&parsed).unwrap()
}

fn query(e: &mut Editor, q: Value) -> Value {
    let parsed: Query = serde_json::from_value(q).unwrap();
    e.query(&parsed).unwrap()
}

#[test]
fn add_query_animate_and_cascade_delete_all_six_constraints() {
    let mut e = Editor::new();
    let b1 = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": 1, "x": 50, "y": 50, "boneLength": 60}]),
    )[0];
    let b2 = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": b1, "x": 60, "y": 0, "boneLength": 60}]),
    )[0];
    let path_shape = apply(
        &mut e,
        json!([{"op": "addPath", "parentId": 1, "closed": false, "vertices": [{"x": 110, "y": 50}, {"x": 110, "y": 130}]}]),
    )[0];
    let target = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": 1, "kind": "rect", "rect": [120, 120, 20, 20]}]),
    )[0];
    let g = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "Group", "parentId": 1, "props": {"x": 20, "y": 30}}}]),
    )[0];

    let ik = apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": b2, "targetId": target, "strength": 1.0, "kind": {"type": "ik", "chainCount": 2, "invertDirection": true}}]),
    )[0];
    let xform = apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": g, "targetId": target, "kind": {"type": "transform", "copyX": true, "copyY": false, "copyRotation": true, "copyScale": true}}]),
    )[0];
    let rot = apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": g, "targetId": target, "kind": {"type": "rotation", "offsetAngle": FRAC_PI_2}}]),
    )[0];
    let scale = apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": g, "targetId": target, "kind": {"type": "scale", "copyX": true, "copyY": false}}]),
    )[0];
    let dist = apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": g, "targetId": target, "kind": {"type": "distance", "distance": 45, "distanceMode": "max"}}]),
    )[0];
    let follow = apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": target, "targetId": path_shape, "kind": {"type": "followPath", "pathOffset": 0.5, "orient": false, "offsetAngle": 0.2}}]),
    )[0];

    let rig = query(&mut e, json!({"query": "rig"}));
    assert_eq!(rig["constraints"].as_array().unwrap().len(), 6);
    assert_eq!(rig["constraints"][0]["id"], ik);
    assert_eq!(rig["constraints"][0]["type"], "ik");
    assert_eq!(rig["constraints"][0]["chainCount"], 2);
    assert_eq!(rig["constraints"][0]["invertDirection"], true);
    assert_eq!(rig["constraints"][1]["id"], xform);
    assert_eq!(rig["constraints"][2]["id"], rot);
    assert_eq!(rig["constraints"][3]["id"], scale);
    assert_eq!(rig["constraints"][4]["id"], dist);
    assert_eq!(rig["constraints"][4]["distanceMode"], "max");
    assert_eq!(rig["constraints"][5]["id"], follow);
    assert_eq!(rig["constraints"][5]["orient"], false);

    // Posed hitTest & rig query reflect solved FollowPath + IK!
    // FollowPath moves `target` from (130, 130) to path midpoint (110, 90), and IK reaches target!
    let target_hit = query(
        &mut e,
        json!({"query": "hitTest", "x": 110, "y": 90, "tolerance": 1}),
    );
    assert!(
        target_hit.as_array().unwrap().contains(&json!(target)),
        "{target_hit}"
    );
    let b2_tip = rig["bones"][1]["tip"].as_array().unwrap();
    assert!((b2_tip[0].as_f64().unwrap() - 110.0).abs() < 1.0);
    assert!((b2_tip[1].as_f64().unwrap() - 90.0).abs() < 1.0);

    let samples = query(&mut e, json!({"query": "pathSamples", "id": path_shape}));
    assert_eq!(samples.as_array().unwrap().len(), 129);
    assert_eq!(samples[0], json!([110.0, 50.0]));
    assert_eq!(samples[64], json!([110.0, 90.0]));
    assert_eq!(samples[128], json!([110.0, 130.0]));
    let on_group = serde_json::from_value(json!({"query": "pathSamples", "id": g})).unwrap();
    assert_eq!(e.query(&on_group).unwrap_err().code(), "notShape");

    // Animate FollowPath pathOffset via `keyed` + `set` and check posed rig at t=1.
    let anim = apply(&mut e, json!([{"op": "addAnimation", "duration": 1.0}]))[0];
    apply(
        &mut e,
        json!([
            {"op": "setKeyframe", "animationId": anim, "id": follow, "key": "pathOffset", "time": 0, "value": 0},
            {"op": "keyed", "animationId": anim, "time": 1.0, "commands": [
                {"op": "set", "id": follow, "key": "pathOffset", "value": 1.0},
                {"op": "set", "id": ik, "key": "strength", "value": 0.5}
            ]}
        ]),
    );
    let posed = query(
        &mut e,
        json!({"query": "rig", "animation": anim, "time": 1.0}),
    );
    assert!((posed["constraints"][5]["pathOffset"].as_f64().unwrap() - 1.0).abs() < 1e-5);
    assert!((posed["constraints"][0]["strength"].as_f64().unwrap() - 0.5).abs() < 1e-5);

    // Format 1.4 export & validate cleanly; summary includes constraints.
    let bytes = e.export_binary();
    let (mut doc, _) = from_bytes(&bytes).unwrap();
    validate(&mut doc).unwrap();
    let summary = query(&mut e, json!({"query": "summary"}));
    assert!(summary.to_string().contains("IKConstraint"));

    // Deleting target cascades all constraints targeting it (including keyframes on `ik`).
    let before_del = e.save_json();
    apply(&mut e, json!([{"op": "delete", "id": target}]));
    let after_del = query(&mut e, json!({"query": "rig"}));
    assert_eq!(after_del["constraints"], json!([]));
    let (mut doc2, _) = from_bytes(&e.export_binary()).unwrap();
    validate(&mut doc2).unwrap();
    assert!(e.undo().unwrap());
    assert_eq!(e.save_json(), before_del);
    assert!(e.redo().unwrap());
    assert_eq!(
        query(&mut e, json!({"query": "rig"}))["constraints"],
        json!([])
    );
}

#[test]
fn add_and_set_constraint_validate_all_errors() {
    let mut e = Editor::new();
    let bone = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": 1, "x": 0, "y": 0}]),
    )[0];
    let bone2 = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": bone, "x": 50, "y": 0}]),
    )[0];
    let shape_empty = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "Shape", "parentId": 1}}]),
    )[0];
    let target = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": 1, "kind": "rect", "rect": [0, 0, 10, 10]}]),
    )[0];
    let board2 = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "Artboard", "props": {"width": 100, "height": 100}}}]),
    )[0];
    let foreign = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": board2, "kind": "rect", "rect": [0, 0, 10, 10]}]),
    )[0];

    // Wrong parent for IK (Shape cannot own IKConstraint)
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: target,
            target_id: bone,
            kind: ConstraintKind::Ik {
                chain_count: Some(1),
                invert_direction: None,
                pole_target_id: None,
            },
            strength: None,
        }]),
        Err(EditError::WrongParent {
            type_name: "IKConstraint",
            ..
        })
    ));

    // Self-target and target inside IK chain
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: bone2,
            target_id: bone,
            kind: ConstraintKind::Ik {
                chain_count: Some(2),
                invert_direction: None,
                pole_target_id: None,
            },
            strength: None,
        }]),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: target,
            target_id: target,
            kind: ConstraintKind::Distance {
                distance: Some(10.0),
                distance_mode: Some(DistanceMode::Min),
            },
            strength: None,
        }]),
        Err(EditError::BadCommand(_))
    ));

    // Foreign artboard & FollowPath requiring geometry
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: bone,
            target_id: foreign,
            kind: ConstraintKind::Rotation { offset_angle: None },
            strength: None,
        }]),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: target,
            target_id: shape_empty,
            kind: ConstraintKind::FollowPath {
                path_offset: None,
                orient: None,
                offset_angle: None,
            },
            strength: None,
        }]),
        Err(EditError::BadCommand(_))
    ));

    // Bad numeric parameters
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: bone,
            target_id: target,
            kind: ConstraintKind::Ik {
                chain_count: Some(0),
                invert_direction: None,
                pole_target_id: None,
            },
            strength: None,
        }]),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: bone,
            target_id: target,
            kind: ConstraintKind::Rotation {
                offset_angle: Some(f32::NAN),
            },
            strength: None,
        }]),
        Err(EditError::NonFinite { key: "offsetAngle" })
    ));
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: bone,
            target_id: target,
            kind: ConstraintKind::Distance {
                distance: Some(-1.0),
                distance_mode: None,
            },
            strength: Some(1.0),
        }]),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: bone,
            target_id: target,
            kind: ConstraintKind::Scale {
                copy_x: None,
                copy_y: None,
            },
            strength: Some(f32::INFINITY),
        }]),
        Err(EditError::NonFinite { key: "strength" })
    ));

    // Create valid IK & Distance constraints and validate `Command::Set` rejects bad updates.
    let ik = apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": bone2, "targetId": target, "kind": {"type": "ik", "chainCount": 2}}]),
    )[0];
    let dist = apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": target, "targetId": bone2, "kind": {"type": "distance", "distance": 20}}]),
    )[0];
    assert!(matches!(
        e.apply(
            &serde_json::from_value::<Vec<Command>>(json!([
                {"op": "set", "id": ik, "key": "strength", "value": 1.2}
            ]))
            .unwrap()
        ),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(
            &serde_json::from_value::<Vec<Command>>(json!([
                {"op": "set", "id": ik, "key": "chainCount", "value": 17}
            ]))
            .unwrap()
        ),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(
            &serde_json::from_value::<Vec<Command>>(json!([
                {"op": "set", "id": ik, "key": "constraintTargetId", "value": bone}
            ]))
            .unwrap()
        ),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(
            &serde_json::from_value::<Vec<Command>>(json!([
                {"op": "set", "id": dist, "key": "distance", "value": -5}
            ]))
            .unwrap()
        ),
        Err(EditError::BadCommand(_))
    ));

    // Widening chainCount via Set or Unset so the IK chain engulfs its own target must fail.
    let ik_short = apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": bone2, "targetId": bone, "kind": {"type": "ik", "chainCount": 1}}]),
    )[0];
    assert!(matches!(
        e.apply(
            &serde_json::from_value::<Vec<Command>>(json!([
                {"op": "set", "id": ik_short, "key": "chainCount", "value": 2}
            ]))
            .unwrap()
        ),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(
            &serde_json::from_value::<Vec<Command>>(json!([
                {"op": "unset", "id": ik_short, "key": "chainCount"}
            ]))
            .unwrap()
        ),
        Err(EditError::BadCommand(_))
    ));

    // Deleting all artboards causes addConstraint to return NoArtboard cleanly.
    apply(
        &mut e,
        json!([{"op": "delete", "id": 1}, {"op": "delete", "id": board2}]),
    );
    assert!(matches!(
        e.apply(&[Command::AddConstraint {
            parent_id: 1,
            target_id: 2,
            kind: ConstraintKind::Rotation { offset_angle: None },
            strength: None,
        }]),
        Err(EditError::NoArtboard)
    ));
}

#[test]
fn ik_pole_target_and_mesh_skinning() {
    let mut e = Editor::new();
    let b0 = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": 1, "x": 100, "y": 100, "boneLength": 40}]),
    )[0];
    let b1 = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": b0, "x": 40, "y": 0, "boneLength": 40}]),
    )[0];
    let target = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "Group", "parentId": 1, "props": {"x": 140, "y": 100}}}]),
    )[0];
    let pole = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "Group", "parentId": 1, "props": {"x": 120, "y": 40}}}]),
    )[0];
    let ik = apply(
        &mut e,
        json!([{
            "op": "addConstraint",
            "parentId": b1,
            "targetId": target,
            "kind": { "type": "ik", "chainCount": 2, "poleTargetId": pole }
        }]),
    )[0];
    let rig = e
        .query(&Query::Rig {
            animation: None,
            time: 0.0,
        })
        .unwrap();
    let ik_info = rig["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == ik)
        .unwrap();
    assert_eq!(ik_info["poleTargetId"], pole);
    assert!(ik_info["polePos"].is_array());

    // Skin + setVertexWeights on Mesh / MeshVertex
    let shape = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "Shape", "parentId": 1}}]),
    )[0];
    let mesh = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "Mesh", "parentId": shape}}]),
    )[0];
    let v0 = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "MeshVertex", "parentId": mesh, "props": {"x": 0, "y": 0, "u": 0, "v": 0}}}]),
    )[0];
    let _v1 = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "MeshVertex", "parentId": mesh, "props": {"x": 40, "y": 0, "u": 1, "v": 0}}}]),
    )[0];
    let _v2 = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "MeshVertex", "parentId": mesh, "props": {"x": 20, "y": 40, "u": 0.5, "v": 1}}}]),
    )[0];
    apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "MeshTriangle", "parentId": mesh, "props": {"i0": 0, "i1": 1, "i2": 2}}}]),
    );
    apply(
        &mut e,
        json!([{"op": "bindSkin", "pathId": mesh, "boneIds": [b0, b1]}]),
    );
    apply(
        &mut e,
        json!([{"op": "setVertexWeights", "vertexId": v0, "weights": [{"boneId": b0, "weight": 0.5}, {"boneId": b1, "weight": 0.5}]}]),
    );
    let rig2 = e
        .query(&Query::Rig {
            animation: None,
            time: 0.0,
        })
        .unwrap();
    assert_eq!(rig2["skins"].as_array().unwrap().len(), 1);
    assert_eq!(rig2["skins"][0]["vertices"].as_array().unwrap().len(), 3);
}
