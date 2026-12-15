use std::sync::Arc;

use vbie_draw::{Command, Encoder, Verb, decode};
use vbie_format::read_json;
use vbie_runtime::hit;
use vbie_runtime::{File, Fit, Instance, Viewport};

fn load_instance(objects: &str, sm: Option<&str>) -> Instance {
    let json = format!(
        r#"{{"format":"vbie","version":{{"major":1,"minor":3}},"minRuntime":{{"major":1,"minor":3}},"objects":[{objects}]}}"#
    );
    let (doc, _) = match read_json(json.as_bytes()) {
        Ok(v) => v,
        Err(e) => panic!("bad test JSON: {e}"),
    };
    let file = Arc::new(File::from_document(&doc));
    match Instance::new(file, None, sm) {
        Ok(i) => i,
        Err(e) => panic!("instance failed: {e}"),
    }
}

fn draw_cmds(inst: &mut Instance) -> Vec<Command> {
    let mut enc = Encoder::new();
    inst.draw(
        Viewport {
            width: 400.0,
            height: 400.0,
            fit: Fit::Contain,
        },
        &mut enc,
    );
    match decode(enc.as_bytes()) {
        Ok(c) => c,
        Err(e) => panic!("decode failed: {e}"),
    }
}

fn find_define_path(cmds: &[Command], id: u32) -> vbie_draw::Path {
    cmds.iter()
        .find_map(|c| match c {
            Command::DefinePath { id: pid, path } if *pid == id => Some(path.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing DefinePath {id}: {cmds:?}"))
}

fn find_update_path(cmds: &[Command], id: u32) -> vbie_draw::Path {
    cmds.iter()
        .find_map(|c| match c {
            Command::UpdatePath { id: pid, path } if *pid == id => Some(path.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing UpdatePath {id}: {cmds:?}"))
}

fn assert_pt_near(pt: [f32; 2], ex: f32, ey: f32) {
    assert!(
        (pt[0] - ex).abs() < 1e-3 && (pt[1] - ey).abs() < 1e-3,
        "expected ({ex}, {ey}), got {pt:?}"
    );
}

#[test]
fn rigid_bone_chain_transforms_child_shape() {
    // Artboard 400x400, Bone1 at (100, 100) rot 90deg -> Bone2 at (40, 0) -> Shape Rect 20x10 at (10, 0).
    // World of Shape = (100, 100) + rot90(40 + 10, 0) = (100, 150).
    let mut inst = load_instance(
        r##"
        {"type":"Artboard","id":1,"width":400,"height":400},
        {"type":"Bone","id":2,"parentId":1,"name":"Root","x":100,"y":100,"rotation":1.5707964,"boneLength":40,"opacity":0.5},
        {"type":"Bone","id":3,"parentId":2,"name":"Tip","x":40,"y":0,"boneLength":20},
        {"type":"Shape","id":4,"parentId":3,"x":10,"y":0},
        {"type":"Rect","id":5,"parentId":4,"width":20,"height":10},
        {"type":"Fill","id":6,"parentId":4},
        {"type":"SolidColor","id":7,"parentId":6,"color":"#FFFF0000"}
    "##,
        None,
    );
    let nodes = inst.nodes();
    assert_eq!(nodes.len(), 3);
    assert!(nodes[0].geometry.is_none()); // Bone has no geometry
    let shape_world = nodes[2].world.0;
    assert!((shape_world[4] - 100.0).abs() < 1e-3, "{shape_world:?}");
    assert!((shape_world[5] - 150.0).abs() < 1e-3, "{shape_world:?}");

    let cmds = draw_cmds(&mut inst);
    assert!(cmds.iter().any(|c| matches!(c, Command::FillSolid { .. })));
}

#[test]
fn bind_pose_identity_and_animated_two_bone_cubic_skin_with_effect() {
    // Shape at (50, 50) contains a forward-declared Bone chain Root(50,50) -> Child(50,0) rotated +90deg at t=1.
    // Vertex 0 (0,0) bound 100% to Root; Vertex 1 (100,0) cubic handles bound 100% to Child; Vertex 2 (50,20) 50/50 blended.
    // At t=1: Vertex 1 -> (50, 50) with handle (+10, 0) => c2=(60, 50).
    // Vertex 2 under Root = (50, 20), under Child rotated +90deg around (100,50) = (30, 50); 50/50 blend = (40, 35).
    let base_objs = r##"
        {"type":"Artboard","id":1,"width":400,"height":400},
        {"type":"Shape","id":10,"parentId":1,"x":50,"y":50},
        {"type":"PointsPath","id":11,"parentId":10,"closed":false},
        {"type":"Vertex","id":12,"parentId":11,"x":0,"y":0},
        {"type":"VertexWeight","id":20,"parentId":12,"boneId":2,"weight":1},
        {"type":"Vertex","id":13,"parentId":11,"x":100,"y":0,"vertexKind":"cubic","inX":0,"inY":-10,"outX":0,"outY":10},
        {"type":"VertexWeight","id":21,"parentId":13,"boneId":3,"weight":1},
        {"type":"Vertex","id":14,"parentId":11,"x":50,"y":20},
        {"type":"VertexWeight","id":22,"parentId":14,"boneId":2,"weight":0.5},
        {"type":"VertexWeight","id":23,"parentId":14,"boneId":3,"weight":0.5},
        {"type":"Skin","id":15,"parentId":11,"bindTX":50,"bindTY":50},
        {"type":"SkinBone","id":16,"parentId":15,"boneId":2,"bindTX":50,"bindTY":50},
        {"type":"SkinBone","id":17,"parentId":15,"boneId":3,"bindTX":100,"bindTY":50},
        {"type":"Stroke","id":18,"parentId":10,"thickness":4},
        {"type":"SolidColor","id":19,"parentId":18,"color":"#FF00FF00"},
        {"type":"TrimPath","id":24,"parentId":18,"start":0,"end":0.9},
        {"type":"Bone","id":2,"parentId":1,"x":50,"y":50,"boneLength":50},
        {"type":"Bone","id":3,"parentId":2,"x":50,"y":0,"boneLength":50},
        {"type":"Animation","id":30,"duration":1,"loop":"oneShot"},
        {"type":"KeyedProperty","id":31,"parentId":30,"objectId":3,"property":"rotation"},
        {"type":"Keyframe","id":32,"parentId":31,"time":0,"value":0},
        {"type":"Keyframe","id":33,"parentId":31,"time":1,"value":1.5707964}
    "##;
    let mut inst = load_instance(base_objs, None);

    // At t = 0 (bind pose): path matches unskinned local vertices
    let cmds_t0 = draw_cmds(&mut inst);
    let define_p1 = find_define_path(&cmds_t0, 1);
    assert_pt_near(define_p1.points[0], 0.0, 0.0);
    assert_pt_near(define_p1.points[3], 100.0, 0.0);
    assert_pt_near(*define_p1.points.last().unwrap(), 50.0, 20.0);

    // Advance to t = 1.0 -> ChildBone rotated +90 deg -> both DEFINE_PATH became UPDATE_PATH (path 1 & effect path 2)
    inst.advance(1.0);
    let cmds_t1 = draw_cmds(&mut inst);
    let updates: Vec<u32> = cmds_t1
        .iter()
        .filter_map(|c| match c {
            Command::UpdatePath { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(updates, vec![1, 2]);

    let updated_p1 = find_update_path(&cmds_t1, 1);
    assert_eq!(updated_p1.verbs, vec![Verb::Move, Verb::Cubic, Verb::Cubic]);
    assert_pt_near(updated_p1.points[2], 60.0, 50.0); // rotated cubic in-handle
    assert_pt_near(updated_p1.points[3], 50.0, 50.0); // 100% ChildBone
    assert_pt_near(updated_p1.points[6], 40.0, 10.0); // 50/50 blend of (50,20) and (30,0)

    // Hit testing reflects the deformed geometry at t = 1 (world = (50,50) + (50,50) = (100,100))
    let views = inst.nodes();
    let shape_view = views.iter().find(|v| v.id == 10).unwrap();
    assert!(hit::node_hit(shape_view, [100.0, 100.0], 1.0));
    assert!(!hit::node_hit(shape_view, [150.0, 50.0], 0.5)); // moved away from bind pose!

    // Seeking back to None restores exact bind pose vertices
    assert!(inst.seek(None, 0.0));
    let cmds_reset = draw_cmds(&mut inst);
    let reset_p1 = find_define_path(&cmds_reset, 1);
    assert_pt_near(reset_p1.points[0], 0.0, 0.0);
    assert_pt_near(reset_p1.points[3], 100.0, 0.0);
    assert_pt_near(*reset_p1.points.last().unwrap(), 50.0, 20.0);
}

#[test]
fn weight_animation_and_shape_ancestor_dirty_tracking() {
    // Part A: animating VertexWeight.weight between Bone 2 (stationary at origin) and Bone 3 (shifted +40 in X)
    // must mark path dirty, emit UpdatePath, and move the vertex smoothly from (0,0) -> (20,0) -> (40,0).
    // Part B: translating Shape ancestor Group 9 (+25 in Y) must emit UpdatePath for both base & TrimPath effect paths
    // so world-space vertex positions remain anchored to stationary Bone 2/3.
    let objs = r##"
        {"type":"Artboard","id":1,"width":400,"height":400},
        {"type":"Bone","id":2,"parentId":1,"x":0,"y":0,"boneLength":20},
        {"type":"Bone","id":3,"parentId":1,"x":40,"y":0,"boneLength":20},
        {"type":"Group","id":9,"parentId":1,"x":0,"y":0},
        {"type":"Shape","id":10,"parentId":9,"x":0,"y":0},
        {"type":"PointsPath","id":11,"parentId":10,"closed":false},
        {"type":"Vertex","id":12,"parentId":11,"x":0,"y":0},
        {"type":"VertexWeight","id":20,"parentId":12,"boneId":2,"weight":1},
        {"type":"VertexWeight","id":21,"parentId":12,"boneId":3,"weight":0},
        {"type":"Vertex","id":13,"parentId":11,"x":0,"y":40},
        {"type":"VertexWeight","id":22,"parentId":13,"boneId":2,"weight":1},
        {"type":"Skin","id":15,"parentId":11},
        {"type":"SkinBone","id":16,"parentId":15,"boneId":2},
        {"type":"SkinBone","id":17,"parentId":15,"boneId":3},
        {"type":"Stroke","id":18,"parentId":10,"thickness":2},
        {"type":"SolidColor","id":19,"parentId":18,"color":"#FFFFFFFF"},
        {"type":"TrimPath","id":24,"parentId":18,"start":0,"end":0.8},
        {"type":"Animation","id":30,"duration":2,"loop":"oneShot"},
        {"type":"KeyedProperty","id":31,"parentId":30,"objectId":20,"property":"weight"},
        {"type":"Keyframe","id":32,"parentId":31,"time":0,"value":1},
        {"type":"Keyframe","id":33,"parentId":31,"time":1,"value":0},
        {"type":"KeyedProperty","id":34,"parentId":30,"objectId":21,"property":"weight"},
        {"type":"Keyframe","id":35,"parentId":34,"time":0,"value":0},
        {"type":"Keyframe","id":36,"parentId":34,"time":1,"value":1},
        {"type":"KeyedProperty","id":37,"parentId":30,"objectId":9,"property":"y"},
        {"type":"Keyframe","id":38,"parentId":37,"time":1,"value":0},
        {"type":"Keyframe","id":39,"parentId":37,"time":2,"value":25}
    "##;
    let mut inst = load_instance(objs, None);
    let p0 = find_define_path(&draw_cmds(&mut inst), 1);
    assert_pt_near(p0.points[0], 0.0, 0.0);

    // t = 0.5: weight 0.5 / 0.5 -> Bone 2 (0,0) + Bone 3 (40,0) => (20, 0)
    inst.advance(0.5);
    let cmds_half = draw_cmds(&mut inst);
    assert_pt_near(find_update_path(&cmds_half, 1).points[0], 20.0, 0.0);
    assert!(
        cmds_half
            .iter()
            .any(|c| matches!(c, Command::UpdatePath { id: 2, .. }))
    );

    // t = 1.0: weight 0 / 1 -> Bone 3 (40, 0)
    inst.advance(0.5);
    assert_pt_near(
        find_update_path(&draw_cmds(&mut inst), 1).points[0],
        40.0,
        0.0,
    );

    // t = 2.0: Shape ancestor Group 9 shifted y=+25; stationary bones keep world point at (40, 0),
    // so shape-local vertex must move to (40, -25) via UpdatePath (path 1 & TrimPath effect 2).
    inst.advance(1.0);
    let cmds_t2 = draw_cmds(&mut inst);
    assert_pt_near(find_update_path(&cmds_t2, 1).points[0], 40.0, -25.0);
    assert!(
        cmds_t2
            .iter()
            .any(|c| matches!(c, Command::UpdatePath { id: 2, .. }))
    );
}

#[test]
fn enforces_skin_bone_and_vertex_weight_budgets_and_hostile_refs() {
    // 64 valid SkinBones on identity Bones (300..363) plus 65th valid Bone 364 shifted +100 in X:
    // vertex weighted only to Bone 364 must stay unmoved because Skin caps at MAX_BONES_PER_SKIN = 64.
    // Another vertex has 5 valid positive weights (4 on identity Bone 2 + 5th on shifted Bone 3 at +100):
    // must stay at (0,0) because Vertex caps at MAX_WEIGHTS_PER_VERTEX = 4.
    // Also exercises duplicate SkinBone refs, dangling/non-Bone/cross-artboard refs, negative/NaN weights,
    // singular bind matrix, and negative boneLength.
    let mut bones = String::new();
    let mut skin_bones = String::new();
    for k in 0..61 {
        let bid = 300 + k;
        let sbid = 400 + k;
        bones.push_str(&format!(
            r#"{{"type":"Bone","id":{bid},"parentId":1,"x":0,"y":0,"boneLength":10}},"#
        ));
        skin_bones.push_str(&format!(
            r#"{{"type":"SkinBone","id":{sbid},"parentId":15,"boneId":{bid}}},"#
        ));
    }
    let objs = format!(
        r##"
        {{"type":"Artboard","id":1,"width":200,"height":200}},
        {{"type":"Artboard","id":90,"width":100,"height":100}},
        {{"type":"Bone","id":91,"parentId":90,"x":0,"y":0}},
        {{"type":"Bone","id":2,"parentId":1,"x":0,"y":0,"boneLength":30}},
        {{"type":"Bone","id":3,"parentId":1,"x":100,"y":0,"boneLength":-10}},
        {{"type":"Bone","id":4,"parentId":1,"x":100,"y":0,"boneLength":10}},
        {bones}
        {{"type":"Bone","id":364,"parentId":1,"x":100,"y":0,"boneLength":10}},
        {{"type":"Shape","id":10,"parentId":1,"x":0,"y":0}},
        {{"type":"PointsPath","id":11,"parentId":10,"closed":false}},
        {{"type":"Vertex","id":12,"parentId":11,"x":0,"y":0}},
        {{"type":"VertexWeight","id":200,"parentId":12,"boneId":2,"weight":1}},
        {{"type":"VertexWeight","id":201,"parentId":12,"boneId":2,"weight":1}},
        {{"type":"VertexWeight","id":202,"parentId":12,"boneId":2,"weight":1}},
        {{"type":"VertexWeight","id":203,"parentId":12,"boneId":2,"weight":1}},
        {{"type":"VertexWeight","id":204,"parentId":12,"boneId":3,"weight":100}},
        {{"type":"Vertex","id":13,"parentId":11,"x":50,"y":0}},
        {{"type":"VertexWeight","id":210,"parentId":13,"boneId":364,"weight":1}},
        {{"type":"Vertex","id":14,"parentId":11,"x":10,"y":10}},
        {{"type":"VertexWeight","id":220,"parentId":14,"boneId":91,"weight":1}},
        {{"type":"VertexWeight","id":221,"parentId":14,"boneId":3,"weight":-3}},
        {{"type":"VertexWeight","id":222,"parentId":14,"boneId":4,"weight":1}},
        {{"type":"Skin","id":15,"parentId":11}},
        {{"type":"SkinBone","id":16,"parentId":15,"boneId":2}},
        {{"type":"SkinBone","id":17,"parentId":15,"boneId":2,"bindTX":999}},
        {{"type":"SkinBone","id":18,"parentId":15,"boneId":3}},
        {{"type":"SkinBone","id":19,"parentId":15,"boneId":91}},
        {{"type":"SkinBone","id":22,"parentId":15,"boneId":4,"bindXX":0,"bindYY":0}},
        {skin_bones}
        {{"type":"SkinBone","id":464,"parentId":15,"boneId":364}},
        {{"type":"Fill","id":28,"parentId":10}},
        {{"type":"SolidColor","id":29,"parentId":28,"color":"#FFFFFFFF"}}
    "##
    );
    let mut inst = load_instance(&objs, None);
    let path = find_define_path(&draw_cmds(&mut inst), 1);
    assert_pt_near(path.points[0], 0.0, 0.0); // 5th weight on Bone 3 ignored (MAX_WEIGHTS_PER_VERTEX = 4)
    assert_pt_near(path.points[1], 50.0, 0.0); // 65th+ SkinBone 364 ignored (MAX_BONES_PER_SKIN = 64)
    assert_pt_near(path.points[2], 10.0, 10.0); // cross-artboard, negative, & singular bind-matrix weights ignored
}

#[test]
fn state_machine_and_reset_update_skinned_paths() {
    let objs = r##"
        {"type":"Artboard","id":1,"width":400,"height":400},
        {"type":"Bone","id":2,"parentId":1,"x":50,"y":50,"boneLength":50},
        {"type":"Shape","id":10,"parentId":1,"x":50,"y":50},
        {"type":"PointsPath","id":11,"parentId":10,"closed":false},
        {"type":"Vertex","id":12,"parentId":11,"x":0,"y":0},
        {"type":"VertexWeight","id":20,"parentId":12,"boneId":2,"weight":1},
        {"type":"Vertex","id":13,"parentId":11,"x":50,"y":0},
        {"type":"VertexWeight","id":21,"parentId":13,"boneId":2,"weight":1},
        {"type":"Skin","id":15,"parentId":11,"bindTX":50,"bindTY":50},
        {"type":"SkinBone","id":16,"parentId":15,"boneId":2,"bindTX":50,"bindTY":50},
        {"type":"Stroke","id":18,"parentId":10,"thickness":2},
        {"type":"SolidColor","id":19,"parentId":18,"color":"#FFFFFFFF"},
        {"type":"Animation","id":30,"name":"Idle","duration":1},
        {"type":"KeyedProperty","id":31,"parentId":30,"objectId":2,"property":"rotation"},
        {"type":"Keyframe","id":32,"parentId":31,"time":0,"value":0},
        {"type":"Animation","id":40,"name":"Bend","duration":1},
        {"type":"KeyedProperty","id":41,"parentId":40,"objectId":2,"property":"rotation"},
        {"type":"Keyframe","id":42,"parentId":41,"time":0,"value":1.5707964},
        {"type":"StateMachine","id":100,"name":"SM"},
        {"type":"BoolInput","id":101,"parentId":100,"name":"bend","value":false},
        {"type":"StateMachineLayer","id":110,"parentId":100,"name":"L1"},
        {"type":"EntryState","id":111,"parentId":110},
        {"type":"AnimationState","id":114,"parentId":110,"animationId":30},
        {"type":"AnimationState","id":115,"parentId":110,"animationId":40},
        {"type":"StateTransition","id":120,"parentId":111,"targetId":114,"duration":0},
        {"type":"StateTransition","id":121,"parentId":114,"targetId":115,"duration":0},
        {"type":"BoolCondition","id":122,"parentId":121,"inputId":101,"op":"equal","boolValue":true}
    "##;
    let mut inst = load_instance(objs, Some("SM"));
    let p0 = find_define_path(&draw_cmds(&mut inst), 1);
    assert_pt_near(p0.points[1], 50.0, 0.0);

    // Condition starts false, so advancing keeps Idle bind pose.
    assert!(!inst.advance(0.1));
    assert!(inst.set_bool("bend", true));
    assert!(inst.advance(0.1));
    let p1 = find_update_path(&draw_cmds(&mut inst), 1);
    assert_pt_near(p1.points[1], 0.0, 50.0); // rotated +90deg in SM state

    inst.reset();
    let p_reset = find_update_path(&draw_cmds(&mut inst), 1);
    assert_pt_near(p_reset.points[1], 50.0, 0.0); // reset restores Idle bind pose
}
