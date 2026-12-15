use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use vbie_draw::{Command, Encoder, Verb, decode};
use vbie_format::read_json;
use vbie_runtime::hit;
use vbie_runtime::{File, Fit, Instance, Viewport};

fn load_instance(objects: &str) -> Instance {
    let json = format!(
        r#"{{"format":"vbie","version":{{"major":1,"minor":3}},"minRuntime":{{"major":1,"minor":3}},"objects":[{objects}]}}"#
    );
    let (doc, _) = match read_json(json.as_bytes()) {
        Ok(v) => v,
        Err(e) => panic!("bad test JSON: {e}"),
    };
    let file = Arc::new(File::from_document(&doc));
    match Instance::new(file, None, None) {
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
    // Shape at (50, 50) contains a forward-declared Bone chain Root(50,50) -> Child(50,0) rotated 90deg at t=1.
    // Vertex 0 (0,0) bound 100% to Root; Vertex 1 (100,0) cubic handles bound 100% to Child; Vertex 2 (50,20) 50/50 blended.
    // Vertex 1 at bind pose = world(150, 50) -> shape local (100, 0). When Child rotates +90deg around (100, 50):
    // world = (100, 50) + rot90(50, 0) = (100, 100) -> shape local (50, 50)!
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
    let mut inst = load_instance(base_objs);

    // At t = 0 (bind pose): path matches unskinned local vertices
    let cmds_t0 = draw_cmds(&mut inst);
    let define_pts = cmds_t0
        .iter()
        .find_map(|c| match c {
            Command::DefinePath { id: 1, path } => Some(path.points.clone()),
            _ => None,
        })
        .unwrap();
    assert!((define_pts[0][0] - 0.0).abs() < 1e-4 && define_pts[0][1].abs() < 1e-4);
    assert!((define_pts[1][0] - 0.0).abs() < 1e-4 && (define_pts[1][1] - 0.0).abs() < 1e-4); // in handle starts after move+line
    assert!(
        (define_pts.last().unwrap()[0] - 50.0).abs() < 1e-4
            && (define_pts.last().unwrap()[1] - 20.0).abs() < 1e-4
    );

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

    let updated_p1 = cmds_t1
        .iter()
        .find_map(|c| match c {
            Command::UpdatePath { id: 1, path } => Some(path.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(updated_p1.verbs, vec![Verb::Move, Verb::Cubic, Verb::Cubic]);
    // Vertex 1 moved from (100, 0) to (50, 50)
    let v1 = updated_p1.points[3];
    assert!(
        (v1[0] - 50.0).abs() < 1e-3 && (v1[1] - 50.0).abs() < 1e-3,
        "{v1:?}"
    );
    // Its in_handle was (0, -10), weighted 100% by rot90 -> (+10, 0) relative to (50, 50) => (60, 50)
    let c2 = updated_p1.points[2];
    assert!(
        (c2[0] - 60.0).abs() < 1e-3 && (c2[1] - 50.0).abs() < 1e-3,
        "{c2:?}"
    );

    // Hit testing reflects the deformed geometry at t = 1 (world = (50,50) + (50,50) = (100,100))
    let views = inst.nodes();
    let shape_view = views.iter().find(|v| v.id == 10).unwrap();
    assert!(hit::node_hit(shape_view, [100.0, 100.0], 1.0));
    assert!(!hit::node_hit(shape_view, [150.0, 50.0], 0.5)); // moved away from bind pose!

    // Seeking back to None restores bind pose cleanly
    assert!(inst.seek(None, 0.0));
    let cmds_reset = draw_cmds(&mut inst);
    assert!(
        cmds_reset
            .iter()
            .any(|c| matches!(c, Command::DefinePath { id: 1, .. }))
    );

    let _ = FRAC_PI_2;
}

#[test]
fn hostile_skin_inputs_degenerate_matrices_and_weight_animation() {
    // Singular bind matrix (bindXX=0, bindYY=0), negative/NaN weight, cross-artboard bone, >4 weights, animated weight.
    let mut excess_weights = String::new();
    for k in 0..8 {
        excess_weights.push_str(&format!(
            r#"{{"type":"VertexWeight","id":{},"parentId":12,"boneId":2,"weight":0.25}},"#,
            200 + k
        ));
    }
    let mut excess_bones = String::new();
    for k in 0..70 {
        let bid = 300 + k;
        let sbid = 400 + k;
        excess_bones.push_str(&format!(
            r#"{{"type":"Bone","id":{bid},"parentId":1,"x":0,"y":0,"boneLength":10}},
               {{"type":"SkinBone","id":{sbid},"parentId":15,"boneId":{bid},"bindXX":0,"bindYY":0}},"#,
        ));
    }
    let objs = format!(
        r##"
        {{"type":"Artboard","id":1,"width":200,"height":200}},
        {{"type":"Artboard","id":90,"width":100,"height":100}},
        {{"type":"Bone","id":91,"parentId":90,"x":0,"y":0}},
        {{"type":"Bone","id":2,"parentId":1,"x":10,"y":20,"boneLength":30}},
        {{"type":"Shape","id":10,"parentId":1,"x":0,"y":0}},
        {{"type":"PointsPath","id":11,"parentId":10,"closed":false}},
        {{"type":"Vertex","id":12,"parentId":11,"x":0,"y":0}},
        {excess_weights}
        {{"type":"Vertex","id":13,"parentId":11,"x":50,"y":0}},
        {{"type":"VertexWeight","id":21,"parentId":13,"boneId":91,"weight":1}},
        {{"type":"VertexWeight","id":22,"parentId":13,"boneId":2,"weight":-3}},
        {{"type":"Skin","id":15,"parentId":11}},
        {{"type":"SkinBone","id":16,"parentId":15,"boneId":2,"bindTX":10,"bindTY":20}},
        {{"type":"SkinBone","id":17,"parentId":15,"boneId":91}},
        {excess_bones}
        {{"type":"Fill","id":18,"parentId":10}},
        {{"type":"SolidColor","id":19,"parentId":18,"color":"#FFFFFFFF"}},
        {{"type":"Animation","id":50,"duration":1}},
        {{"type":"KeyedProperty","id":51,"parentId":50,"objectId":200,"property":"weight"}},
        {{"type":"Keyframe","id":52,"parentId":51,"time":0,"value":0}},
        {{"type":"Keyframe","id":53,"parentId":51,"time":1,"value":1}}
    "##
    );
    let mut inst = load_instance(&objs);
    let cmds = draw_cmds(&mut inst);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Command::DefinePath { id: 1, .. }))
    );
    inst.advance(0.5);
    let cmds2 = draw_cmds(&mut inst);
    assert!(!cmds2.is_empty());
}
