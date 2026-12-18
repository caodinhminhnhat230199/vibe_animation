//! Format 1.7 state machine extras: BlendState2D, Additive layer blend,
//! KeyboardListener, layer_debug_states, and force_state (T-26).

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{BASIC, SCENE, x};
use vbie_runtime::{File, Instance};

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-2
}

fn json_v17(objects: &str) -> String {
    format!(
        r#"{{"format":"vbie","version":{{"major":1,"minor":7}},"objects":[{SCENE},{objects}]}}"#
    )
}

fn instance_v17(objects: &str) -> Instance {
    let file = Arc::new(File::from_json(json_v17(objects).as_bytes()).unwrap());
    Instance::new(file, None, Some("SM")).unwrap()
}

#[test]
fn blend_state_2d_inverse_distance_weights() {
    // Shape 2 base x is 50; animations 10=10, 20=90, plus 40=50, 50=130.
    let objects = format!(
        r##"{BASIC},
{{"type":"NumberInput","id":104,"parentId":100,"name":"lx","value":0}},
{{"type":"NumberInput","id":105,"parentId":100,"name":"ly","value":0}},
{{"type":"Animation","id":40,"name":"TopLeft","duration":1,"loop":"oneShot"}},
{{"type":"KeyedProperty","id":41,"parentId":40,"objectId":2,"property":"x"}},
{{"type":"Keyframe","id":42,"parentId":41,"time":0,"value":50}},
{{"type":"Animation","id":50,"name":"TopRight","duration":1,"loop":"oneShot"}},
{{"type":"KeyedProperty","id":51,"parentId":50,"objectId":2,"property":"x"}},
{{"type":"Keyframe","id":52,"parentId":51,"time":0,"value":130}},
{{"type":"BlendState2D","id":150,"parentId":110,"xInputId":104,"yInputId":105}},
{{"type":"BlendAnimation2D","id":151,"parentId":150,"animationId":10,"posX":0,"posY":0}},
{{"type":"BlendAnimation2D","id":152,"parentId":150,"animationId":20,"posX":1,"posY":0}},
{{"type":"BlendAnimation2D","id":153,"parentId":150,"animationId":40,"posX":0,"posY":1}},
{{"type":"BlendAnimation2D","id":154,"parentId":150,"animationId":50,"posX":1,"posY":1}},
{{"type":"StateTransition","id":120,"parentId":111,"targetId":150,"duration":0}}"##
    );
    let mut inst = instance_v17(&objects);
    assert!(near(x(&inst), 10.0));

    assert!(inst.set_number("lx", 1.0));
    assert!(inst.set_number("ly", 0.0));
    inst.advance(0.0);
    assert!(near(x(&inst), 90.0));

    // Equal distance to all 4 corners -> average of (10, 90, 50, 130) = 70.
    assert!(inst.set_number("lx", 0.5));
    assert!(inst.set_number("ly", 0.5));
    inst.advance(0.0);
    assert!(near(x(&inst), 70.0));

    // Interior asymmetric sample (0.25, 0.0): inverse-d^2 weights:
    // w0=16, w1=16/9, w2=16/17, w3=16/25
    assert!(inst.set_number("lx", 0.25));
    assert!(inst.set_number("ly", 0.0));
    inst.advance(0.0);
    let w0 = 1.0 / (0.25_f64 * 0.25);
    let w1 = 1.0 / (0.75_f64 * 0.75);
    let w2 = 1.0 / (0.25_f64 * 0.25 + 1.0);
    let w3 = 1.0 / (0.75_f64 * 0.75 + 1.0);
    let want = (10.0 * w0 + 90.0 * w1 + 50.0 * w2 + 130.0 * w3) / (w0 + w1 + w2 + w3);
    assert!(near(x(&inst), want as f32), "got {}, want {want}", x(&inst));
}

#[test]
fn additive_layer_blends_delta_over_base() {
    // Layer 0 sets Left (x=10). Layer 1 (additive) has Entry->214 (x=60, delta +10 over base 50)
    // and transition on go=true (0.5s) to 215 (Right: x=90, delta +40 over base 50).
    let objects = format!(
        r##"{BASIC},
{{"type":"Animation","id":40,"name":"Bump","duration":1,"loop":"oneShot"}},
{{"type":"KeyedProperty","id":41,"parentId":40,"objectId":2,"property":"x"}},
{{"type":"Keyframe","id":42,"parentId":41,"time":0,"value":60}},
{{"type":"StateTransition","id":120,"parentId":111,"targetId":114,"duration":0}},
{{"type":"StateMachineLayer","id":210,"parentId":100,"name":"Add","layerBlend":"additive"}},
{{"type":"EntryState","id":211,"parentId":210}},
{{"type":"AnyState","id":212,"parentId":210}},
{{"type":"ExitState","id":213,"parentId":210}},
{{"type":"AnimationState","id":214,"parentId":210,"animationId":40}},
{{"type":"AnimationState","id":215,"parentId":210,"animationId":20}},
{{"type":"StateTransition","id":220,"parentId":211,"targetId":214,"duration":0}},
{{"type":"StateTransition","id":221,"parentId":214,"targetId":215,"duration":0.5}},
{{"type":"BoolCondition","id":222,"parentId":221,"inputId":101,"op":"equal"}}"##
    );
    let mut inst = instance_v17(&objects);
    // Steady additive delta: 10 + (60 - 50) = 20.
    assert!(near(x(&inst), 20.0), "initial additive x = {}", x(&inst));

    // Mid-mix (t = 0.25 of 0.5s): additive layer blends delta +10 and delta +40 -> +25 -> 35.
    assert!(inst.set_bool("go", true));
    inst.advance(0.25);
    assert!(near(x(&inst), 35.0), "mid-mix additive x = {}", x(&inst));

    // Settled: 10 + (90 - 50) = 50.
    inst.advance(0.25);
    assert!(near(x(&inst), 50.0), "settled additive x = {}", x(&inst));
}

#[test]
fn keyboard_listener_fires_actions_and_debug_force_state() {
    let objects = format!(
        r##"{BASIC},
{{"type":"Event","id":200,"name":"jump"}},
{{"type":"StateTransition","id":120,"parentId":111,"targetId":114,"duration":0}},
{{"type":"StateTransition","id":121,"parentId":114,"targetId":115,"duration":0.5}},
{{"type":"BoolCondition","id":122,"parentId":121,"inputId":101,"op":"equal"}},
{{"type":"KeyboardListener","id":300,"parentId":100,"keyCode":"Space","keyEvent":"down"}},
{{"type":"ListenerBoolChange","id":301,"parentId":300,"inputId":101,"boolChange":"setTrue"}},
{{"type":"ListenerFireEvent","id":302,"parentId":300,"eventId":200}},
{{"type":"KeyboardListener","id":310,"parentId":100,"keyCode":"Escape","keyEvent":"up"}},
{{"type":"ListenerBoolChange","id":311,"parentId":310,"inputId":101,"boolChange":"setFalse"}}"##
    );
    let mut inst = instance_v17(&objects);
    assert_eq!(inst.get_bool("go"), Some(false));
    assert!(!inst.key("Enter", true));
    assert!(inst.key("Space", true));
    assert_eq!(inst.get_bool("go"), Some(true));
    let evs: Vec<_> = inst
        .drain_events()
        .into_iter()
        .map(|e| e.name.to_string())
        .collect();
    assert_eq!(evs, vec!["jump".to_owned()]);

    // Up event ignored on `down` listener; matches `up` listener for Escape.
    assert!(!inst.key("Space", false));
    assert!(inst.key("Escape", false));
    assert_eq!(inst.get_bool("go"), Some(false));

    // Debug state during transition + force_state.
    assert!(inst.key("Space", true));
    inst.advance(0.25);
    let dbg = inst.layer_debug_states();
    assert_eq!(dbg.len(), 1);
    assert_eq!(dbg[0].active_state_id, Some(115));
    assert_eq!(dbg[0].mix_from_state_id, Some(114));
    assert!(dbg[0].mix_progress.is_some());

    assert!(inst.key("Escape", false));
    assert!(inst.force_state(0, 114));
    assert!(near(x(&inst), 10.0));
    let dbg_after = inst.layer_debug_states();
    assert_eq!(dbg_after[0].active_state_id, Some(114));
    assert_eq!(dbg_after[0].mix_progress, None);
    assert!(!inst.force_state(3, 114));
    assert!(!inst.force_state(0, 9999));
}
