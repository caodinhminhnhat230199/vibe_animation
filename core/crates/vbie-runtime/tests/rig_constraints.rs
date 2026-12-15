use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use vbie_draw::{Command, Encoder, Verb, decode};
use vbie_format::read_json;
use vbie_runtime::{File, Fit, Instance, Viewport, hit};

fn load_instance(objects: &str, sm: Option<&str>) -> Instance {
    let json = format!(
        r#"{{"format":"vbie","version":{{"major":1,"minor":4}},"minRuntime":{{"major":1,"minor":4}},"objects":[{objects}]}}"#
    );
    let (doc, _) = match read_json(json.as_bytes()) {
        Ok(v) => v,
        Err(e) => panic!("valid JSON: {e}"),
    };
    let file = Arc::new(File::from_document(&doc));
    match Instance::new(file, None, sm) {
        Ok(v) => v,
        Err(e) => panic!("valid instance: {e}"),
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
        Ok(v) => v,
        Err(e) => panic!("valid draw list: {e}"),
    }
}

fn node_world(inst: &Instance, id: u32) -> vbie_draw::Mat2D {
    inst.nodes()
        .into_iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("missing node {id}"))
        .world
}

fn bone_tip(world: vbie_draw::Mat2D, len: f32) -> [f32; 2] {
    [world.0[0] * len + world.0[4], world.0[1] * len + world.0[5]]
}

fn assert_pt_near(actual: [f32; 2], ex: f32, ey: f32, tol: f32) {
    assert!(
        (actual[0] - ex).abs() <= tol && (actual[1] - ey).abs() <= tol,
        "expected ({ex}, {ey}) +/- {tol}, got {actual:?}"
    );
}

#[test]
fn ik_one_two_three_bones_and_invert_direction() {
    // 1-bone aim
    let inst1 = load_instance(
        r#"{"type":"Artboard","id":1,"width":400,"height":400},
           {"type":"Bone","id":2,"parentId":1,"x":0,"y":0,"boneLength":60},
           {"type":"Group","id":3,"parentId":1,"x":0,"y":120},
           {"type":"IKConstraint","id":4,"parentId":2,"constraintTargetId":3,"chainCount":1}"#,
        None,
    );
    let w2 = node_world(&inst1, 2);
    assert_pt_near(bone_tip(w2, 60.0), 0.0, 60.0, 1e-3);

    // 2-bone analytic IK with bend vs invertDirection
    let make_2bone = |invert: bool, tx: f32, ty: f32| {
        load_instance(
            &format!(
                r#"{{"type":"Artboard","id":1,"width":400,"height":400}},
                   {{"type":"Bone","id":2,"parentId":1,"x":0,"y":0,"boneLength":100}},
                   {{"type":"Bone","id":3,"parentId":2,"x":100,"y":0,"boneLength":100}},
                   {{"type":"Group","id":4,"parentId":1,"x":{tx},"y":{ty}}},
                   {{"type":"IKConstraint","id":5,"parentId":3,"constraintTargetId":4,"chainCount":2,"invertDirection":{invert}}}"#
            ),
            None,
        )
    };
    let a = make_2bone(false, 100.0, 0.0);
    let b = make_2bone(true, 100.0, 0.0);
    assert_pt_near(bone_tip(node_world(&a, 3), 100.0), 100.0, 0.0, 1e-2);
    assert_pt_near(bone_tip(node_world(&b, 3), 100.0), 100.0, 0.0, 1e-2);
    let elbow_a = node_world(&a, 3).0[5];
    let elbow_b = node_world(&b, 3).0[5];
    assert!(elbow_a < -50.0 && elbow_b > 50.0, "{elbow_a} vs {elbow_b}");

    // Out-of-reach clamps smoothly in target direction.
    let far = make_2bone(false, 0.0, 300.0);
    assert_pt_near(bone_tip(node_world(&far, 3), 100.0), 0.0, 200.0, 1e-2);

    // 3-bone FABRIK (starting collinear at rotation=0 toward collinear reachable target)
    let mut fabrik = load_instance(
        r#"{"type":"Artboard","id":1,"width":400,"height":400},
           {"type":"Bone","id":2,"parentId":1,"x":0,"y":0,"boneLength":60},
           {"type":"Bone","id":3,"parentId":2,"x":60,"y":0,"boneLength":60},
           {"type":"Bone","id":4,"parentId":3,"x":60,"y":0,"boneLength":60},
           {"type":"Group","id":5,"parentId":1,"x":110,"y":0},
           {"type":"IKConstraint","id":6,"parentId":4,"constraintTargetId":5,"chainCount":3},
           {"type":"Animation","id":10,"duration":1.0,"loop":"oneShot"},
           {"type":"KeyedProperty","id":11,"parentId":10,"objectId":5,"property":"x"},
           {"type":"Keyframe","id":12,"parentId":11,"time":0.0,"value":110},
           {"type":"Keyframe","id":13,"parentId":11,"time":1.0,"value":250}"#,
        None,
    );
    assert_pt_near(bone_tip(node_world(&fabrik, 4), 60.0), 110.0, 0.0, 0.1);
    fabrik.seek(Some(0), 1.0);
    assert_pt_near(bone_tip(node_world(&fabrik, 4), 60.0), 180.0, 0.0, 0.1);
}

#[test]
fn transform_rotation_scale_distance_and_strength_animation() {
    let mut inst = load_instance(
        r#"{"type":"Artboard","id":1,"width":400,"height":400},
           {"type":"Group","id":2,"parentId":1,"x":120,"y":80,"rotation":1.5707964,"scaleX":2.0,"scaleY":3.0},
           {"type":"Group","id":3,"parentId":1,"x":0,"y":0,"scaleX":1.0,"scaleY":1.0},
           {"type":"TransformConstraint","id":4,"parentId":3,"constraintTargetId":2,"strength":1.0,"copyX":true,"copyY":false,"copyRotation":true,"copyScale":true},
           {"type":"Group","id":5,"parentId":1,"x":10,"y":20,"rotation":0},
           {"type":"RotationConstraint","id":6,"parentId":5,"constraintTargetId":2,"strength":1.0,"offsetAngle":0.5},
           {"type":"Group","id":7,"parentId":1,"x":0,"y":0},
           {"type":"ScaleConstraint","id":8,"parentId":7,"constraintTargetId":2,"copyX":true,"copyY":false},
           {"type":"Group","id":9,"parentId":1,"x":170,"y":80},
           {"type":"DistanceConstraint","id":10,"parentId":9,"constraintTargetId":2,"distance":30,"distanceMode":"max"},
           {"type":"Group","id":11,"parentId":1,"x":130,"y":80},
           {"type":"DistanceConstraint","id":12,"parentId":11,"constraintTargetId":2,"distance":25,"distanceMode":"min"},
           {"type":"Animation","id":20,"duration":1.0,"loop":"oneShot"},
           {"type":"KeyedProperty","id":21,"parentId":20,"objectId":4,"property":"strength"},
           {"type":"Keyframe","id":22,"parentId":21,"time":0.0,"value":0.0},
           {"type":"Keyframe","id":23,"parentId":21,"time":1.0,"value":1.0}"#,
        None,
    );
    // At t=0, strength=0 -> TransformConstraint keeps node 3 at (0, 0).
    let w3_t0 = node_world(&inst, 3);
    assert_pt_near([w3_t0.0[4], w3_t0.0[5]], 0.0, 0.0, 1e-4);

    // At t=1, TransformConstraint copies X (120), keeps Y (0), copies rot (~PI/2), copies scale (2, 3).
    inst.seek(Some(0), 1.0);
    let w3_t1 = node_world(&inst, 3);
    assert_pt_near([w3_t1.0[4], w3_t1.0[5]], 120.0, 0.0, 1e-3);
    assert!(
        (w3_t1.0[1] - 2.0).abs() < 1e-3 && (w3_t1.0[2] + 3.0).abs() < 1e-3,
        "{w3_t1:?}"
    );

    // RotationConstraint: PI/2 + 0.5
    let w5 = node_world(&inst, 5);
    assert!((w5.0[1].atan2(w5.0[0]) - (FRAC_PI_2 + 0.5)).abs() < 1e-3);

    // ScaleConstraint: copyX=true (2), copyY=false (1)
    let w7 = node_world(&inst, 7);
    assert!((w7.0[0] - 2.0).abs() < 1e-3 && (w7.0[3] - 1.0).abs() < 1e-3);

    // DistanceConstraint: max pulls node 9 (170,80) within 30 of (120,80) -> (150,80).
    let w9 = node_world(&inst, 9);
    assert_pt_near([w9.0[4], w9.0[5]], 150.0, 80.0, 1e-3);

    // DistanceConstraint: min pushes node 11 (130,80) to at least 25 from (120,80) -> (145,80).
    let w11 = node_world(&inst, 11);
    assert_pt_near([w11.0[4], w11.0[5]], 145.0, 80.0, 1e-3);
}

fn hit_top(views: &[vbie_runtime::NodeView<'_>], p: [f32; 2]) -> Option<u32> {
    views
        .iter()
        .rev()
        .find(|v| hit::node_hit(v, p, 0.0))
        .map(|v| v.id)
}

#[test]
fn follow_path_drives_ik_and_skinned_mesh_in_topological_order() {
    // Define IKConstraint FIRST in JSON, FollowPath SECOND: topological sort runs FollowPath before IK!
    let mut inst = load_instance(
        r##"{"type":"Artboard","id":1,"width":400,"height":400},
           {"type":"Shape","id":2,"parentId":1},
           {"type":"PointsPath","id":3,"parentId":2,"closed":false},
           {"type":"Vertex","id":4,"parentId":3,"x":100,"y":0},
           {"type":"Vertex","id":5,"parentId":3,"x":100,"y":100},
           {"type":"Bone","id":6,"parentId":1,"x":0,"y":0,"boneLength":60},
           {"type":"Bone","id":7,"parentId":6,"x":60,"y":0,"boneLength":60},
           {"type":"IKConstraint","id":8,"parentId":7,"constraintTargetId":9,"chainCount":2},
           {"type":"Shape","id":9,"parentId":1,"x":0,"y":0},
           {"type":"Rect","id":10,"parentId":9,"width":20,"height":20},
           {"type":"Fill","id":11,"parentId":9},
           {"type":"SolidColor","id":12,"parentId":11,"color":"#FF22C55E"},
           {"type":"FollowPathConstraint","id":13,"parentId":9,"constraintTargetId":2,"pathOffset":0.0,"orient":true},
           {"type":"Shape","id":14,"parentId":1},
           {"type":"PointsPath","id":15,"parentId":14,"closed":false},
           {"type":"Vertex","id":16,"parentId":15,"x":0,"y":0},
           {"type":"VertexWeight","id":17,"parentId":16,"boneId":6,"weight":1},
           {"type":"Vertex","id":18,"parentId":15,"x":120,"y":0},
           {"type":"VertexWeight","id":19,"parentId":18,"boneId":7,"weight":1},
           {"type":"Skin","id":20,"parentId":15},
           {"type":"SkinBone","id":21,"parentId":20,"boneId":6},
           {"type":"SkinBone","id":22,"parentId":20,"boneId":7,"bindTX":60},
           {"type":"Fill","id":23,"parentId":14},
           {"type":"SolidColor","id":24,"parentId":23,"color":"#FF3B82F6"},
           {"type":"Animation","id":30,"duration":1.0,"loop":"oneShot"},
           {"type":"KeyedProperty","id":31,"parentId":30,"objectId":13,"property":"pathOffset"},
           {"type":"Keyframe","id":32,"parentId":31,"time":0.0,"value":0.0},
           {"type":"Keyframe","id":33,"parentId":31,"time":1.0,"value":1.0}"##,
        None,
    );

    let c0 = draw_cmds(&mut inst);
    // At t=0: FollowPath puts Shape 9 at (100, 0), oriented along +Y (PI/2).
    let w9_t0 = node_world(&inst, 9);
    assert_pt_near([w9_t0.0[4], w9_t0.0[5]], 100.0, 0.0, 1e-3);
    assert_pt_near(bone_tip(node_world(&inst, 7), 60.0), 100.0, 0.0, 0.1);
    assert!(
        c0.iter()
            .any(|c| matches!(c, Command::DefinePath { id: 3, .. }))
    );

    // Hit-test sees Shape 9 at constrained (100, 0) instead of raw (0, 0).
    let views0 = inst.nodes();
    assert_eq!(hit_top(&views0, [100.0, 0.0]), Some(9));
    assert_ne!(hit_top(&views0, [0.0, 0.0]), Some(9));

    // At t=1: FollowPath moves Shape 9 to (100, 100); IK bends Bone 7 tip to ~(95.4, 71.1) or full reach towards (100, 100) [dist 141.4 > 120 -> straight at 45 deg: 84.85, 84.85]; skinned PointsPath id=3 emits UpdatePath!
    inst.seek(Some(0), 1.0);
    let w9_t1 = node_world(&inst, 9);
    assert_pt_near([w9_t1.0[4], w9_t1.0[5]], 100.0, 100.0, 1e-3);
    let expected_end = 120.0 * std::f32::consts::FRAC_1_SQRT_2;
    assert_pt_near(
        bone_tip(node_world(&inst, 7), 60.0),
        expected_end,
        expected_end,
        0.1,
    );
    let c1 = draw_cmds(&mut inst);
    let updated_skin = c1.iter().find_map(|c| match c {
        Command::UpdatePath { id: 3, path } => Some(path.clone()),
        _ => None,
    });
    let Some(skin_path) = updated_skin else {
        panic!("IK change updates skinned path via UpdatePath");
    };
    assert_eq!(skin_path.verbs, [Verb::Move, Verb::Line]);
    assert_pt_near(skin_path.points[1], expected_end, expected_end, 0.2);

    // Reset via seek(None, 0.0) restores base pose cleanly.
    assert!(inst.seek(None, 0.0));
    let w9_base = node_world(&inst, 9);
    assert_pt_near([w9_base.0[4], w9_base.0[5]], 100.0, 0.0, 1e-3);
}

#[test]
fn cycles_hostile_budgets_and_state_machine_reset_do_not_panic() {
    // Mutual cycle + singular target scale=0 + >256 constraints budget + SM reset
    let mut extras = String::new();
    for i in 0..270u32 {
        extras.push_str(&format!(
            r#",{{"type":"RotationConstraint","id":{},"parentId":2,"constraintTargetId":3,"offsetAngle":0.1}}"#,
            100 + i
        ));
    }
    let mut inst = load_instance(
        &format!(
            r##"{{"type":"Artboard","id":1,"width":200,"height":200}},
               {{"type":"Group","id":2,"parentId":1,"x":20,"y":20,"scaleX":0,"scaleY":0}},
               {{"type":"Shape","id":3,"parentId":1,"x":50,"y":50}},
               {{"type":"Rect","id":4,"parentId":3,"width":20,"height":20}},
               {{"type":"Fill","id":5,"parentId":3}},
               {{"type":"SolidColor","id":6,"parentId":5,"color":"#FFFFFFFF"}},
               {{"type":"TransformConstraint","id":7,"parentId":2,"constraintTargetId":3}},
               {{"type":"TransformConstraint","id":8,"parentId":3,"constraintTargetId":2}},
               {{"type":"StateMachine","id":20,"name":"SM"}},
               {{"type":"StateMachineLayer","id":21,"parentId":20,"name":"L"}},
               {{"type":"EntryState","id":22,"parentId":21}},
               {{"type":"AnimationState","id":23,"parentId":21,"animationId":30}},
               {{"type":"StateTransition","id":24,"parentId":22,"targetId":23,"duration":0}},
               {{"type":"Animation","id":30,"duration":1.0,"loop":"loop"}},
               {{"type":"KeyedProperty","id":31,"parentId":30,"objectId":3,"property":"x"}},
               {{"type":"Keyframe","id":32,"parentId":31,"time":0.0,"value":50}},
               {{"type":"Keyframe","id":33,"parentId":31,"time":1.0,"value":150}}{extras}"##
        ),
        Some("SM"),
    );
    assert!(inst.advance(0.5));
    let _ = draw_cmds(&mut inst);
    inst.reset();
    let _ = draw_cmds(&mut inst);
}
