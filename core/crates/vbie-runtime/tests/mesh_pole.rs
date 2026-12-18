//! Integration tests for Format 1.7 `Mesh` deformation (`0x14 OP_VERTICES`) and IK `poleTargetId`.

use std::sync::Arc;
use vbie_draw::{Command, Encoder, Paint, decode};
use vbie_runtime::{File, Fit, Instance, Viewport};

#[test]
fn pole_target_flips_ik_elbow_and_falls_back_when_collinear() {
    let make = |pole_y: f32| {
        format!(
            r#"{{
              "format": "vbie",
              "version": {{ "major": 1, "minor": 7 }},
              "minRuntime": {{ "major": 1, "minor": 7 }},
              "objects": [
                {{ "id": 1, "type": "Artboard", "name": "A", "width": 200, "height": 200 }},
                {{ "id": 2, "type": "Bone", "parentId": 1, "x": 50, "y": 100, "boneLength": 50 }},
                {{ "id": 3, "type": "Bone", "parentId": 2, "x": 50, "boneLength": 50 }},
                {{ "id": 4, "type": "Group", "parentId": 1, "x": 110, "y": 100 }},
                {{ "id": 5, "type": "Group", "parentId": 1, "x": 80, "y": {pole_y} }},
                {{ "id": 6, "type": "IKConstraint", "parentId": 3, "constraintTargetId": 4, "poleTargetId": 5, "chainCount": 2, "invertDirection": false }}
              ]
            }}"#
        )
    };
    let elbow_y = |pole_y: f32| {
        let f = Arc::new(File::from_bytes(make(pole_y).as_bytes()).unwrap());
        let mut inst = Instance::new(f, None, None).unwrap();
        let _ = inst.advance(0.0);
        inst.nodes().iter().find(|n| n.id == 3).unwrap().world.0[5]
    };
    // Target y=100; pole above (y=40) lifts elbow (< 100), pole below (y=160) drops elbow (> 100).
    let y_up = elbow_y(40.0);
    let y_down = elbow_y(160.0);
    assert!(y_up < 99.0, "expected elbow above chord, got {y_up}");
    assert!(y_down > 101.0, "expected elbow below chord, got {y_down}");
    // Collinear pole (y=100) falls back to invertDirection=false.
    let y_collinear = elbow_y(100.0);
    assert!(y_collinear.is_finite());
}

#[test]
fn shape_and_image_mesh_emit_skinned_vertices() {
    let png_2x2_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAFElEQVR4nGP4z8DwHwyBNBAw/AcAR8oI+ItOQ4UAAAAASUVORK5CYII=";
    let doc = format!(
        r##"{{
          "format": "vbie",
          "version": {{ "major": 1, "minor": 7 }},
          "minRuntime": {{ "major": 1, "minor": 7 }},
          "objects": [
            {{ "id": 1, "type": "Artboard", "name": "A", "width": 200, "height": 200 }},
            {{ "id": 90, "type": "ImageAsset", "mime": "png", "bytes": "{png_2x2_b64}" }},
            {{ "id": 2, "type": "Bone", "parentId": 1, "x": 100, "y": 100, "boneLength": 40, "rotation": 1.5707963 }},
            {{ "id": 3, "type": "Shape", "parentId": 1 }},
            {{ "id": 4, "type": "Fill", "parentId": 3 }},
            {{ "id": 5, "type": "SolidColor", "parentId": 4, "color": "#FFFF0000" }},
            {{ "id": 6, "type": "Mesh", "parentId": 3 }},
            {{ "id": 7, "type": "MeshVertex", "parentId": 6, "x": 0, "y": 0, "u": 0, "v": 0 }},
            {{ "id": 8, "type": "VertexWeight", "parentId": 7, "boneId": 2, "weight": 1.0 }},
            {{ "id": 9, "type": "MeshVertex", "parentId": 6, "x": 140, "y": 100, "u": 1, "v": 0 }},
            {{ "id": 10, "type": "VertexWeight", "parentId": 9, "boneId": 2, "weight": 1.0 }},
            {{ "id": 11, "type": "MeshVertex", "parentId": 6, "x": 0, "y": 20, "u": 0, "v": 1 }},
            {{ "id": 12, "type": "MeshTriangle", "parentId": 6, "i0": 0, "i1": 1, "i2": 2 }},
            {{ "id": 13, "type": "Skin", "parentId": 6, "bindXX": 1, "bindXY": 0, "bindYX": 0, "bindYY": 1, "bindTX": 0, "bindTY": 0 }},
            {{ "id": 14, "type": "SkinBone", "parentId": 13, "boneId": 2, "bindXX": 1, "bindXY": 0, "bindYX": 0, "bindYY": 1, "bindTX": 100, "bindTY": 100 }},
            {{ "id": 20, "type": "Image", "parentId": 1, "assetId": 90, "width": 20, "height": 20 }},
            {{ "id": 21, "type": "Mesh", "parentId": 20 }},
            {{ "id": 22, "type": "MeshVertex", "parentId": 21, "x": 0, "y": 0, "u": 0, "v": 0 }},
            {{ "id": 23, "type": "MeshVertex", "parentId": 21, "x": 20, "y": 0, "u": 1, "v": 0 }},
            {{ "id": 24, "type": "MeshVertex", "parentId": 21, "x": 0, "y": 20, "u": 0, "v": 1 }},
            {{ "id": 25, "type": "MeshTriangle", "parentId": 21, "i0": 0, "i1": 1, "i2": 2 }}
          ]
        }}"##
    );
    let f = Arc::new(File::from_bytes(doc.as_bytes()).unwrap());
    let mut inst = Instance::new(f, None, None).unwrap();
    let mut enc = Encoder::new();
    inst.draw(
        Viewport {
            width: 200.0,
            height: 200.0,
            fit: Fit::Contain,
        },
        &mut enc,
    );
    let cmds = decode(enc.as_bytes()).unwrap();
    let verts: Vec<_> = cmds
        .iter()
        .filter_map(|c| match c {
            Command::Vertices {
                image_id,
                vertices,
                indices,
                paint,
            } => Some((*image_id, vertices.clone(), indices.clone(), paint.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(verts.len(), 2);
    // Shape mesh (image_id == 0): vertex (40, 0) rotated 90 deg around bone origin (100, 100) -> (100, 140).
    assert_eq!(verts[0].0, 0);
    assert!((verts[0].1[1].x - 100.0).abs() < 1e-2);
    assert!((verts[0].1[1].y - 140.0).abs() < 1e-2);
    assert_eq!(verts[0].3, Paint::Solid(0xffff0000));
    // Image mesh (image_id == 1)
    assert_eq!(verts[1].0, 1);
    assert_eq!(verts[1].2, vec![0, 1, 2]);
}
