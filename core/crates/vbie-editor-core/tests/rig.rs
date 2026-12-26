#![allow(clippy::unwrap_used)]

use std::f32::consts::FRAC_PI_2;

use serde_json::{Value, json};
use vbie_editor_core::{Command, EditError, Editor, Query, WeightIn};
use vbie_format::{from_bytes, validate};
use vbie_schema::types;

fn apply(e: &mut Editor, cmds: Value) -> Vec<u32> {
    let parsed: Vec<Command> = serde_json::from_value(cmds).unwrap();
    e.apply(&parsed).unwrap()
}

fn apply_err(e: &mut Editor, cmds: Value) -> EditError {
    let parsed: Vec<Command> = serde_json::from_value(cmds).unwrap();
    e.apply(&parsed).unwrap_err()
}

fn query(e: &mut Editor, q: Value) -> Value {
    let q: Query = serde_json::from_value(q).unwrap();
    e.query(&q).unwrap()
}

#[test]
fn add_bone_tree_bounds_hit_test_and_transforms() {
    let mut e = Editor::new();
    // Root bone with default length (50) and auto name "Bone 1".
    let root = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": 1, "x": 100, "y": 150}]),
    )[0];
    // Child bone chained at (50, 0) with custom length 40 & rotation 0.
    let tip = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": root, "x": 50, "y": 0, "boneLength": 40, "name": "Tip"}]),
    )[0];

    let tree = query(&mut e, json!({"query": "tree"}));
    assert_eq!(tree["children"][0]["type"], "Bone");
    assert_eq!(tree["children"][0]["name"], "Bone 1");
    assert_eq!(tree["children"][0]["children"][0]["name"], "Tip");

    // Rig query reports exact world start/tip coordinates.
    let rig = query(&mut e, json!({"query": "rig"}));
    assert_eq!(rig["bones"].as_array().unwrap().len(), 2);
    assert_eq!(rig["bones"][0]["start"], json!([100.0, 150.0]));
    assert_eq!(rig["bones"][0]["tip"], json!([150.0, 150.0]));
    assert_eq!(
        rig["bones"][0]["world"],
        json!([1.0, 0.0, 0.0, 1.0, 100.0, 150.0])
    );
    assert_eq!(rig["bones"][1]["start"], json!([150.0, 150.0]));
    assert_eq!(rig["bones"][1]["tip"], json!([190.0, 150.0]));

    // Bounds, hitTest, inRect & transform/place/group/duplicate/setSize all support Bone.
    let bounds = query(&mut e, json!({"query": "bounds", "ids": [root]}));
    assert_eq!(bounds["aabb"], json!([100.0, 150.0, 90.0, 0.0]));
    assert_eq!(
        query(
            &mut e,
            json!({"query": "hitTest", "x": 170, "y": 152, "tolerance": 1})
        ),
        json!([tip, root])
    );
    assert_eq!(
        query(
            &mut e,
            json!({"query": "inRect", "rect": [95, 145, 20, 10]})
        ),
        json!([root])
    );

    // Group & Ungroup Bone, Duplicate & Transform Bone cleanly.
    let grp = apply(&mut e, json!([{"op": "group", "ids": [root]}]))[0];
    apply(
        &mut e,
        json!([{"op": "transform", "ids": [root], "matrix": [1, 0, 0, 1, 10, 20]}]),
    );
    let rig = query(&mut e, json!({"query": "rig"}));
    assert_eq!(rig["bones"][0]["start"], json!([110.0, 170.0]));
    apply(&mut e, json!([{"op": "ungroup", "ids": [grp]}]));
    assert!(
        query(&mut e, json!({"query": "tree"}))["children"]
            .as_array()
            .unwrap()
            .len()
            == 1
    );

    let copy_ids = apply(&mut e, json!([{"op": "duplicate", "ids": [root]}]));
    assert_eq!(copy_ids.len(), 1);
    assert!(e.undo().unwrap());
    assert!(e.redo().unwrap());

    // Round-trip save_json & export_binary produce format 1.3.
    let bin = e.export_binary();
    let (mut doc_rt, report) = from_bytes(&bin).unwrap();
    assert_eq!(
        (report.source_version.major, report.source_version.minor),
        (1, 3)
    );
    assert_eq!((doc_rt.min_runtime.major, doc_rt.min_runtime.minor), (1, 3));
    assert!(validate(&mut doc_rt).is_ok());
    let json_text = e.save_json();
    assert!(json_text.contains("\"minor\": 3"));
}

#[test]
fn bind_skin_auto_weights_replaces_and_deforms_when_posed() {
    let mut e = Editor::new();
    let b1 = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": 1, "x": 50, "y": 100, "boneLength": 50}]),
    )[0];
    let b2 = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": b1, "x": 50, "y": 0, "boneLength": 50}]),
    )[0];
    // Path along (50, 100) -> (100, 100) -> (150, 100) -> offset (125, 130).
    let shape = apply(
        &mut e,
        json!([{
            "op": "addPath",
            "parentId": 1,
            "closed": false,
            "vertices": [
                {"x": 50, "y": 100},
                {"x": 100, "y": 100},
                {"x": 150, "y": 100},
                {"x": 125, "y": 130}
            ]
        }]),
    )[0];
    let path_info = query(&mut e, json!({"query": "path", "id": shape}));
    let path_id = path_info["paths"][0]["id"].as_u64().unwrap() as u32;
    let verts: Vec<u32> = path_info["paths"][0]["vertices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap() as u32)
        .collect();

    let skin_id = apply(
        &mut e,
        json!([{"op": "bindSkin", "pathId": path_id, "boneIds": [b1, b2, b1]}]),
    )[0];
    let rig = query(&mut e, json!({"query": "rig"}));
    assert_eq!(rig["skins"].as_array().unwrap().len(), 1);
    assert_eq!(rig["skins"][0]["id"], skin_id);
    assert_eq!(rig["skins"][0]["pathId"], path_id);
    assert_eq!(rig["skins"][0]["shapeId"], shape);
    // Deduplicated [b1, b2]
    assert_eq!(rig["skins"][0]["boneIds"], json!([b1, b2]));
    let v_weights = rig["skins"][0]["vertices"].as_array().unwrap();
    // v0 lies on b1 only (distance 0): weight 1.0 on b1
    assert_eq!(
        v_weights[0]["weights"],
        json!([{"boneId": b1, "weight": 1.0}])
    );
    // v1 sits on elbow joint (zero distance to BOTH b1 & b2): split 0.5 / 0.5
    assert_eq!(
        v_weights[1]["weights"],
        json!([{"boneId": b1, "weight": 0.5}, {"boneId": b2, "weight": 0.5}])
    );
    // v2 lies on b2 only: weight 1.0 on b2
    assert_eq!(
        v_weights[2]["weights"],
        json!([{"boneId": b2, "weight": 1.0}])
    );
    // v3 is closer to b2 (d = 30) than b1 (d = sqrt(25^2 + 30^2)): weights sum to 1.0 and favor b2
    let w3 = v_weights[3]["weights"].as_array().unwrap();
    assert_eq!(w3.len(), 2);
    let sum3: f64 = w3.iter().map(|x| x["weight"].as_f64().unwrap()).sum();
    assert!((sum3 - 1.0).abs() < 1e-5, "{sum3}");
    assert!(w3[0]["boneId"] == b2 && w3[0]["weight"].as_f64().unwrap() > 0.6);

    // Re-binding replaces previous Skin and VertexWeight children atomically.
    let skin2 = apply(
        &mut e,
        json!([{"op": "bindSkin", "pathId": path_id, "boneIds": [b2]}]),
    )[0];
    assert_ne!(skin2, skin_id);
    let rig2 = query(&mut e, json!({"query": "rig"}));
    assert_eq!(rig2["skins"].as_array().unwrap().len(), 1);
    assert_eq!(rig2["skins"][0]["boneIds"], json!([b2]));

    // SetVertexWeights replaces weights manually and clears when empty.
    apply(
        &mut e,
        json!([{"op": "setVertexWeights", "vertexId": verts[0], "weights": [{"boneId": b2, "weight": 0.75}]}]),
    );
    apply(
        &mut e,
        json!([{"op": "setVertexWeights", "vertexId": verts[1], "weights": []}]),
    );
    let rig3 = query(&mut e, json!({"query": "rig"}));
    assert_eq!(
        rig3["skins"][0]["vertices"][0]["weights"],
        json!([{"boneId": b2, "weight": 0.75}])
    );
    assert_eq!(rig3["skins"][0]["vertices"][1]["weights"], json!([]));

    // Undo setVertexWeights(verts[1]), setVertexWeights(verts[0]), and rebind restores original 2-bone bind.
    assert!(e.undo().unwrap());
    assert!(e.undo().unwrap());
    assert!(e.undo().unwrap());
    let rig_undo = query(&mut e, json!({"query": "rig"}));
    assert_eq!(rig_undo["skins"][0]["boneIds"], json!([b1, b2]));

    // Animate b2 rotation and query rig at t=1.0 pose (including animated tip and Bounds).
    let anim = apply(&mut e, json!([{"op": "addAnimation", "duration": 1.0}]))[0];
    apply(
        &mut e,
        json!([
            {"op": "setKeyframe", "animationId": anim, "id": b2, "key": "rotation", "time": 0, "value": 0},
            {"op": "setKeyframe", "animationId": anim, "id": b2, "key": "rotation", "time": 1, "value": FRAC_PI_2}
        ]),
    );
    let posed_rig = query(
        &mut e,
        json!({"query": "rig", "animation": anim, "time": 1.0}),
    );
    let tip = posed_rig["bones"][1]["tip"].as_array().unwrap();
    assert!((tip[0].as_f64().unwrap() - 100.0).abs() < 1e-3, "{tip:?}");
    assert!((tip[1].as_f64().unwrap() - 150.0).abs() < 1e-3, "{tip:?}");
    // Posed SetSize via `keyed` measures posed boneLength cleanly.
    apply(
        &mut e,
        json!([
            {"op": "setKeyframe", "animationId": anim, "id": b2, "key": "boneLength", "time": 1, "value": 80},
        ]),
    );
    let posed_bounds = query(
        &mut e,
        json!({"query": "bounds", "ids": [b2], "animation": anim, "time": 1.0}),
    );
    assert!((posed_bounds["obb"]["width"].as_f64().unwrap() - 80.0).abs() < 1e-3);
    apply(
        &mut e,
        json!([{"op": "keyed", "animationId": anim, "time": 1.0, "commands": [{"op": "setSize", "ids": [b2], "width": 160}]}]),
    );
    let scaled_bounds = query(
        &mut e,
        json!({"query": "bounds", "ids": [b2], "animation": anim, "time": 1.0}),
    );
    assert!((scaled_bounds["obb"]["width"].as_f64().unwrap() - 160.0).abs() < 1e-3);
    // Place `shape` behind `b1`/`b2` so posed hitTest selects `b2` on top, and misses unrotated bind segment.
    apply(
        &mut e,
        json!([{"op": "place", "ids": [shape], "parentId": 1, "index": 0}]),
    );
    assert_eq!(
        query(
            &mut e,
            json!({"query": "hitTest", "x": 100, "y": 175, "tolerance": 2, "animation": anim, "time": 1.0})
        ),
        json!([b2, b1])
    );
    assert_eq!(
        query(
            &mut e,
            json!({"query": "hitTest", "x": 175, "y": 100, "tolerance": 0, "animation": anim, "time": 1.0})
        ),
        json!(null)
    );
    // BindSkin executed inside `keyed` captures Pose::BASE bind matrices, so vertex 2 keeps weight 1 on b2.
    apply(
        &mut e,
        json!([{"op": "keyed", "animationId": anim, "time": 1.0, "commands": [{"op": "bindSkin", "pathId": path_id, "boneIds": [b1, b2]}]}]),
    );
    let rig_after_keyed_bind = query(
        &mut e,
        json!({"query": "rig", "animation": anim, "time": 1.0}),
    );
    assert_eq!(rig_after_keyed_bind["skins"][0]["boneIds"], json!([b1, b2]));
    assert_eq!(
        rig_after_keyed_bind["skins"][0]["vertices"][2]["weights"],
        json!([{"boneId": b2, "weight": 1.0}])
    );
    assert!(e.draw(Some(anim), 1.0).unwrap() > 0);
}

#[test]
fn deleting_skin_clears_many_vertex_weights_and_undoes_exactly() {
    let mut e = Editor::new();
    let bone = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": 1, "x": 0, "y": 0}]),
    )[0];
    let vertices: Vec<Value> = (0..512).map(|x| json!({"x": x, "y": 0})).collect();
    let shape = apply(
        &mut e,
        json!([{"op": "addPath", "parentId": 1, "vertices": vertices}]),
    )[0];
    let path = query(&mut e, json!({"query": "path", "id": shape}))["paths"][0]["id"]
        .as_u64()
        .unwrap() as u32;
    let skin = apply(
        &mut e,
        json!([{"op": "bindSkin", "pathId": path, "boneIds": [bone]}]),
    )[0];
    let before = e.save_json();
    let count_weights = |editor: &Editor| {
        from_bytes(&editor.export_binary())
            .unwrap()
            .0
            .objects
            .iter()
            .filter(|o| o.type_key == types::VERTEX_WEIGHT)
            .count()
    };
    assert_eq!(count_weights(&e), 512);

    apply(&mut e, json!([{"op": "delete", "id": skin}]));
    assert_eq!(count_weights(&e), 0);
    assert_eq!(query(&mut e, json!({"query": "rig"}))["skins"], json!([]));
    assert!(e.undo().unwrap());
    assert_eq!(e.save_json(), before);
    assert!(e.redo().unwrap());
    assert_eq!(count_weights(&e), 0);
}

#[test]
fn deleting_skin_cascades_keyed_vertex_weight_animations_and_validates() {
    let mut e = Editor::new();
    let bone = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": 1, "x": 0, "y": 0}]),
    )[0];
    let shape = apply(
        &mut e,
        json!([{"op": "addPath", "parentId": 1, "vertices": [{"x": 0, "y": 0}, {"x": 20, "y": 0}]}]),
    )[0];
    let path = query(&mut e, json!({"query": "path", "id": shape}))["paths"][0]["id"]
        .as_u64()
        .unwrap() as u32;
    let skin = apply(
        &mut e,
        json!([{"op": "bindSkin", "pathId": path, "boneIds": [bone]}]),
    )[0];
    let weight_id = from_bytes(&e.export_binary())
        .unwrap()
        .0
        .objects
        .iter()
        .find(|o| o.type_key == types::VERTEX_WEIGHT)
        .unwrap()
        .id();
    let anim = apply(&mut e, json!([{"op": "addAnimation", "duration": 1.0}]))[0];
    apply(
        &mut e,
        json!([{"op": "setKeyframe", "animationId": anim, "id": weight_id, "key": "weight", "time": 0.5, "value": 0.25}]),
    );
    let before = e.save_json();

    apply(&mut e, json!([{"op": "delete", "id": skin}]));
    let bytes = e.export_binary();
    let (mut doc, _) = from_bytes(&bytes).unwrap();
    validate(&mut doc).unwrap();
    assert!(!doc.objects.iter().any(|o| {
        matches!(
            o.type_key,
            types::VERTEX_WEIGHT | types::KEYED_PROPERTY | types::KEYFRAME
        )
    }));
    assert!(e.undo().unwrap());
    assert_eq!(e.save_json(), before);
    assert!(e.redo().unwrap());
    validate(&mut from_bytes(&e.export_binary()).unwrap().0).unwrap();
}

#[test]
fn rig_commands_validate_all_error_paths() {
    let mut e = Editor::new();
    // AddBone errors: non-finite, non-positive length, wrong parent, cross-artboard parent.
    assert!(matches!(
        e.apply(&[Command::AddBone {
            parent_id: 1,
            x: f32::NAN,
            y: 0.0,
            bone_length: None,
            rotation: None,
            name: None,
            index: None,
        }]),
        Err(EditError::NonFinite { key: "x" })
    ));
    assert!(matches!(
        e.apply(&[Command::AddBone {
            parent_id: 1,
            x: 0.0,
            y: f32::INFINITY,
            bone_length: None,
            rotation: None,
            name: None,
            index: None,
        }]),
        Err(EditError::NonFinite { key: "y" })
    ));
    assert!(matches!(
        e.apply(&[Command::AddBone {
            parent_id: 1,
            x: 0.0,
            y: 0.0,
            bone_length: Some(f32::NAN),
            rotation: None,
            name: None,
            index: None,
        }]),
        Err(EditError::NonFinite { key: "boneLength" })
    ));
    assert!(matches!(
        e.apply(&[Command::AddBone {
            parent_id: 1,
            x: 0.0,
            y: 0.0,
            bone_length: Some(0.0),
            rotation: None,
            name: None,
            index: None,
        }]),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(&[Command::AddBone {
            parent_id: 1,
            x: 0.0,
            y: 0.0,
            bone_length: Some(20.0),
            rotation: Some(f32::INFINITY),
            name: None,
            index: None,
        }]),
        Err(EditError::NonFinite { key: "rotation" })
    ));
    let shape = apply(
        &mut e,
        json!([{"op": "addPath", "parentId": 1, "vertices": [{"x": 0, "y": 0}, {"x": 20, "y": 0}]}]),
    )[0];
    let path_id = query(&mut e, json!({"query": "path", "id": shape}))["paths"][0]["id"]
        .as_u64()
        .unwrap() as u32;
    let v0 = query(&mut e, json!({"query": "path", "id": shape}))["paths"][0]["vertices"][0]["id"]
        .as_u64()
        .unwrap() as u32;
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "addBone", "parentId": shape, "x": 0, "y": 0}])
        ),
        EditError::WrongParent { .. }
    ));

    // Second artboard for cross-artboard rejection.
    let board2 = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "Artboard", "props": {"name": "B2", "width": 100, "height": 100}}}]),
    )[0];
    let bone_b2 = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "Bone", "parentId": board2}}]),
    )[0];
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "addBone", "parentId": board2, "x": 0, "y": 0}])
        ),
        EditError::BadCommand(_)
    ));

    // BindSkin errors: not PointsPath, empty bones, >64 bones, non-Bone, cross-artboard Bone.
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "bindSkin", "pathId": shape, "boneIds": []}])
        ),
        EditError::BadCommand(_)
    ));
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "bindSkin", "pathId": path_id, "boneIds": []}])
        ),
        EditError::BadCommand(_)
    ));
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "bindSkin", "pathId": path_id, "boneIds": [shape]}])
        ),
        EditError::BadCommand(_)
    ));
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "bindSkin", "pathId": path_id, "boneIds": [bone_b2]}])
        ),
        EditError::BadCommand(_)
    ));
    let mut too_many = Vec::new();
    for _ in 0..65 {
        too_many.push(
            apply(
                &mut e,
                json!([{"op": "addBone", "parentId": 1, "x": 0, "y": 0}]),
            )[0],
        );
    }
    assert!(matches!(
        e.apply(&[Command::BindSkin {
            path_id,
            bone_ids: too_many.clone(),
        }]),
        Err(EditError::BadCommand(_))
    ));

    // SetVertexWeights errors: not Vertex, >4 weights, NaN weight, negative weight, dup bone, cross-artboard bone.
    let b0 = too_many[0];
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "setVertexWeights", "vertexId": path_id, "weights": []}])
        ),
        EditError::BadCommand(_)
    ));
    assert!(matches!(
        e.apply(&[Command::SetVertexWeights {
            vertex_id: v0,
            weights: too_many[..5]
                .iter()
                .map(|&bone_id| WeightIn {
                    bone_id,
                    weight: 0.2,
                })
                .collect(),
        }]),
        Err(EditError::BadCommand(_))
    ));
    assert!(matches!(
        e.apply(&[Command::SetVertexWeights {
            vertex_id: v0,
            weights: vec![WeightIn {
                bone_id: b0,
                weight: f32::NAN,
            }],
        }]),
        Err(EditError::NonFinite { key: "weight" })
    ));
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "setVertexWeights", "vertexId": v0, "weights": [{"boneId": b0, "weight": -0.5}]}])
        ),
        EditError::BadCommand(_)
    ));
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "setVertexWeights", "vertexId": v0, "weights": [{"boneId": b0, "weight": 0.5}, {"boneId": b0, "weight": 0.5}]}])
        ),
        EditError::BadCommand(_)
    ));
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "setVertexWeights", "vertexId": v0, "weights": [{"boneId": bone_b2, "weight": 1.0}]}])
        ),
        EditError::BadCommand(_)
    ));
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "setVertexWeights", "vertexId": v0, "weights": []}])
        ),
        EditError::BadCommand(message) if message.contains("no Skin")
    ));
    apply(
        &mut e,
        json!([{"op": "bindSkin", "pathId": path_id, "boneIds": [b0]}]),
    );
    assert!(matches!(
        apply_err(
            &mut e,
            json!([{"op": "setVertexWeights", "vertexId": v0, "weights": [{"boneId": too_many[1], "weight": 1.0}]}])
        ),
        EditError::BadCommand(message) if message.contains("not bound to Skin")
    ));
    apply(
        &mut e,
        json!([{"op": "setVertexWeights", "vertexId": v0, "weights": [{"boneId": b0, "weight": 0.5}]}]),
    );
    assert_eq!(
        query(&mut e, json!({"query": "rig"}))["skins"][0]["vertices"][0]["weights"],
        json!([{"boneId": b0, "weight": 0.5}])
    );

    // Summary includes bones and Skin, and empty editor returns empty rig.
    let s = query(&mut e, json!({"query": "summary"}));
    assert!(s["artboards"][0]["children"].as_array().unwrap().len() > 1);
    apply(
        &mut e,
        json!([{"op": "delete", "id": 1}, {"op": "delete", "id": board2}]),
    );
    assert_eq!(
        query(&mut e, json!({"query": "rig"})),
        json!({"bones": [], "skins": [], "constraints": []})
    );
}

#[test]
fn skin_points_follow_the_bones_and_reject_other_objects() {
    let mut e = Editor::new();
    let bone = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": 1, "x": 50, "y": 100, "boneLength": 60}]),
    )[0];
    let shape = apply(
        &mut e,
        json!([{"op": "addPath", "parentId": 1, "closed": false,
            "vertices": [{"x": 50, "y": 100}, {"x": 110, "y": 100}, {"x": 80, "y": 120}]}]),
    )[0];
    let info = query(&mut e, json!({"query": "path", "id": shape}));
    let path = info["paths"][0]["id"].clone();
    let skin = apply(
        &mut e,
        json!([{"op": "bindSkin", "pathId": path, "boneIds": [bone]}]),
    )[0];
    // The last vertex has no weight: it stays with the shape.
    let last = info["paths"][0]["vertices"][2]["id"].clone();
    apply(
        &mut e,
        json!([{"op": "setVertexWeights", "vertexId": last, "weights": []}]),
    );
    let near = |got: Value, want: [[f64; 2]; 3]| {
        for (g, w) in got.as_array().unwrap().iter().zip(want) {
            for i in 0..2 {
                assert!(
                    (g[i].as_f64().unwrap() - w[i]).abs() < 1e-3,
                    "{got} {want:?}"
                );
            }
        }
        assert_eq!(got.as_array().unwrap().len(), 3);
    };
    let points = json!({"query": "skinPoints", "id": skin});
    near(
        query(&mut e, points.clone()),
        [[50.0, 100.0], [110.0, 100.0], [80.0, 120.0]],
    );
    apply(
        &mut e,
        json!([{"op": "set", "id": bone, "key": "rotation", "value": FRAC_PI_2}]),
    );
    near(
        query(&mut e, points),
        [[50.0, 100.0], [50.0, 160.0], [80.0, 120.0]],
    );
    let q: Query = serde_json::from_value(json!({"query": "skinPoints", "id": shape})).unwrap();
    assert!(matches!(e.query(&q), Err(EditError::BadQuery(_))));
}
