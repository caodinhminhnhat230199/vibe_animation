#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

#[path = "../../tests/common/mod.rs"]
mod common;

use std::sync::Arc;

use common::{BASIC, file, json};
use vbie_format::Value;
use vbie_schema::{BoolChange, ConditionOp, ListenerEvent, StateEventWhen, props};

use crate::File;
use crate::build::anim::interpolators;
use crate::model::state_machine::{ActionDef, ConditionDef, StateKind};
use crate::state_machine::InputValue;

/// The Entry transition 120 to 114.
const ENTRY: &str =
    r#"{"type":"StateTransition","id":120,"parentId":111,"targetId":114,"duration":0}"#;

/// BASIC, ENTRY, then `extra` (may be empty).
fn built(extra: &str) -> Arc<File> {
    let mut objs = vec![BASIC, ENTRY];
    if !extra.is_empty() {
        objs.push(extra);
    }
    file(&objs.join(",\n"))
}

fn names(f: &File, board: usize) -> Vec<&str> {
    let sms = &f.artboards[board].state_machines;
    sms.iter().map(|s| s.name.as_str()).collect()
}

#[test]
fn builds_layers_states_and_transitions() {
    let f = built("");
    let sms = &f.artboards[0].state_machines;
    assert_eq!(sms.len(), 1);
    let sm = &sms[0];
    assert_eq!(sm.name, "SM");
    let inputs: Vec<_> = sm
        .inputs
        .iter()
        .map(|i| (i.name.as_str(), i.default))
        .collect();
    assert_eq!(
        inputs,
        [
            ("go", InputValue::Bool(false)),
            ("level", InputValue::Number(0.0)),
            ("fire", InputValue::Trigger),
        ]
    );
    assert_eq!(sm.layers.len(), 1);
    let l = &sm.layers[0];
    assert_eq!((l.entry, l.any, l.states.len()), (Some(0), Some(1), 6));
    assert!(matches!(l.states[2].kind, StateKind::Exit));
    assert!(matches!(
        l.states[5].kind,
        StateKind::Animation { animation: Some(2), speed, .. } if speed == 1.0
    ));
    let t = &l.states[0].transitions;
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].target, Some(3));
    assert!(t[0].conditions.is_empty());
}

#[test]
fn invalid_references_disable_items() {
    let f = built(
        r##"{"type":"StateTransition","id":121,"parentId":114,"targetId":115,"duration":0.5,"exitTime":0.5,"interruptible":true,"interp":129},
{"type":"BoolCondition","id":122,"parentId":121,"inputId":102},
{"type":"NumberCondition","id":123,"parentId":121,"inputId":102,"op":"greater","value":0.5},
{"type":"TriggerCondition","id":124,"parentId":121,"inputId":101},
{"type":"BoolCondition","id":125,"parentId":121,"inputId":101,"op":"notEqual"},
{"type":"StateTransition","id":126,"parentId":114,"targetId":2,"duration":0},
{"type":"Listener","id":127,"parentId":100,"targetId":116},
{"type":"Listener","id":128,"parentId":100,"targetId":2,"pointerEvent":"enter"},
{"type":"CubicInterpolator","id":129,"x1":0,"y1":0,"x2":1,"y2":1},
{"type":"ListenerBoolChange","id":130,"parentId":128,"inputId":103},
{"type":"ListenerTriggerChange","id":131,"parentId":128,"inputId":103},
{"type":"ListenerBoolChange","id":132,"parentId":128,"inputId":101,"boolChange":"toggle"},
{"type":"ListenerNumberChange","id":133,"parentId":128,"inputId":102,"value":2},
{"type":"ListenerNumberChange","id":134,"parentId":128,"inputId":101,"value":2},
{"type":"ListenerFireEvent","id":135,"parentId":128,"eventId":136},
{"type":"Event","id":136,"name":"ping","payload":"p"},
{"type":"StateEvent","id":137,"parentId":114,"eventId":136,"when":"exit"},
{"type":"StateMachineLayer","id":140,"parentId":100},
{"type":"AnimationState","id":141,"parentId":140,"animationId":10},
{"type":"BlendState1D","id":142,"parentId":140,"inputId":102},
{"type":"BlendAnimation","id":143,"parentId":142,"animationId":10,"value":1},
{"type":"BlendAnimation","id":144,"parentId":142,"animationId":20,"value":0},
{"type":"BlendAnimation","id":145,"parentId":142,"animationId":30,"value":0},
{"type":"BlendState1D","id":146,"parentId":140,"inputId":101}"##,
    );
    let sm = &f.artboards[0].state_machines[0];
    let left = &sm.layers[0].states[3];
    let t = &left.transitions;
    assert_eq!(t.len(), 2);
    assert_eq!(
        (t[0].target, t[0].duration, t[0].exit_time),
        (Some(4), 0.5, 0.5)
    );
    assert!(t[0].interruptible && t[0].interp.is_some());
    assert_eq!(
        t[0].conditions,
        [
            ConditionDef::Never,
            ConditionDef::Number {
                input: 1,
                op: ConditionOp::Greater,
                value: 0.5
            },
            ConditionDef::Never,
            ConditionDef::Bool {
                input: 0,
                op: ConditionOp::NotEqual
            },
        ]
    );
    assert_eq!(t[1].target, None);
    assert!(!t[1].interruptible && t[1].interp.is_none());
    assert_eq!(left.events, [(StateEventWhen::Exit, 0)]);
    assert!(sm.listeners[0].nodes.is_empty());
    let l = &sm.listeners[1];
    assert_eq!(
        (l.nodes.as_slice(), l.event),
        (&[2][..], ListenerEvent::Enter)
    );
    assert_eq!(
        l.actions,
        [
            ActionDef::Trigger { input: 2 },
            ActionDef::Bool {
                input: 0,
                change: BoolChange::Toggle
            },
            ActionDef::Number {
                input: 1,
                value: 2.0
            },
            ActionDef::Fire { event: 0 },
        ]
    );
    let l2 = &sm.layers[1];
    assert_eq!((l2.entry, l2.any), (None, None));
    let StateKind::Blend1D { input, animations } = &l2.states[1].kind else {
        panic!("not a blend state");
    };
    assert_eq!(*input, Some(1));
    assert_eq!(animations, &[(0.0, 1), (0.0, 2), (1.0, 0)]);
    assert!(
        matches!(&l2.states[2].kind, StateKind::Blend1D { input: None, animations } if animations.is_empty())
    );
    assert_eq!(&*f.events[0].name, "ping");
    assert_eq!(&*f.events[0].payload, "p");
}

#[test]
fn listener_nodes_include_descendants() {
    let f = built(
        r#"{"type":"Group","id":40,"parentId":1},
{"type":"Shape","id":41,"parentId":40},
{"type":"Listener","id":121,"parentId":100,"targetId":40}"#,
    );
    assert_eq!(
        f.artboards[0].state_machines[0].listeners[0].nodes,
        [40, 41]
    );
}

#[test]
fn event_keys_sort_by_time() {
    let f = built(
        r#"{"type":"Event","id":150,"name":"a"},
{"type":"EventKey","id":151,"parentId":10,"time":0.75,"eventId":150},
{"type":"EventKey","id":152,"parentId":10,"time":0.25,"eventId":154},
{"type":"EventKey","id":153,"parentId":10,"time":0.25,"eventId":150},
{"type":"Event","id":154,"name":"b"}"#,
    );
    let names: Vec<_> = f.events.iter().map(|e| &*e.name).collect();
    assert_eq!(names, ["a", "b"]);
    let anim = &f.artboards[0].animations[0];
    assert_eq!(anim.event_times, [0.25, 0.25, 0.75]);
    assert_eq!(anim.events, [1, 0, 0]);
}

#[test]
fn a_machine_on_another_artboards_animation_plays_nothing() {
    let f = built(
        r#"{"type":"Artboard","id":60,"name":"B","width":10,"height":10},
{"type":"Shape","id":61,"parentId":60},
{"type":"Animation","id":62,"name":"BX","duration":1},
{"type":"KeyedProperty","id":63,"parentId":62,"objectId":61,"property":"x"},
{"type":"Keyframe","id":64,"parentId":63,"time":0,"value":5},
{"type":"AnimationState","id":121,"parentId":110,"animationId":62},
{"type":"Listener","id":122,"parentId":100,"targetId":61}"#,
    );
    let sm = &f.artboards[0].state_machines[0];
    assert!(matches!(
        sm.layers[0].states[6].kind,
        StateKind::Animation {
            animation: None,
            ..
        }
    ));
    assert!(sm.listeners[0].nodes.is_empty());
    assert!(f.artboards[1].state_machines.is_empty());
}

#[test]
fn listener_nodes_have_a_file_wide_budget() {
    // 256 listeners on a 4096-node subtree use the whole budget.
    let shapes =
        (0..4095).map(|n| format!(r#"{{"type":"Shape","id":{},"parentId":40}}"#, 1000 + n));
    let listeners = (0..257).map(|n| {
        format!(
            r#"{{"type":"Listener","id":{},"parentId":100,"targetId":40}}"#,
            9000 + n
        )
    });
    let group = r#"{"type":"Group","id":40,"parentId":1}"#.to_owned();
    let objs: Vec<String> = std::iter::once(group)
        .chain(shapes)
        .chain(listeners)
        .collect();
    let f = built(&objs.join(",\n"));
    let l = &f.artboards[0].state_machines[0].listeners;
    assert_eq!(super::MAX_LISTENER_NODES, 256 * 4096);
    assert_eq!(l[255].nodes.len(), 4096);
    assert_eq!(l[256].nodes.capacity(), 0);
}

#[test]
fn an_over_budget_walk_disables_every_later_listener() {
    // Group 40 has 6 nodes. With a cap of 10, listener 0 keeps 6 and
    // listener 1 fails with 4 left; the rest, a 1-node target too, are off.
    let mut objs = vec![BASIC.to_owned(), ENTRY.to_owned()];
    objs.push(r#"{"type":"Group","id":40,"parentId":1}"#.to_owned());
    objs.extend((41..46).map(|id| format!(r#"{{"type":"Shape","id":{id},"parentId":40}}"#)));
    let listener = |id, target| {
        format!(r#"{{"type":"Listener","id":{id},"parentId":100,"targetId":{target}}}"#)
    };
    objs.extend((1000..1020).map(|id| listener(id, 40)));
    objs.push(listener(1020, 41));
    let doc = vbie_format::from_bytes(json(&objs.join(",\n")).as_bytes())
        .unwrap()
        .0;
    let (_, events, _) = crate::build::events(&doc.objects);
    let mut boards =
        crate::build::artboards(&doc.objects, &events, &std::collections::HashMap::new());
    boards[0].state_machines.clear();
    let interps = interpolators(&doc.objects);
    let walked = super::add_with_budget(&doc.objects, &mut boards, &events, &interps, 10);
    let l = &boards[0].state_machines[0].listeners;
    assert_eq!(l[0].nodes, [40, 41, 42, 43, 44, 45]);
    assert_eq!(l.len(), 21);
    assert!(l[1..].iter().all(|l| l.nodes.capacity() == 0));
    assert!(walked <= 2 * 10, "walked {walked} nodes");
}

#[test]
fn machines_go_to_the_artboard_of_their_first_state_animation() {
    // SM2's BlendState1D (an animation of B) comes before its AnimationState
    // (an animation of Main); `Empty` resolves nothing.
    let f = built(
        r#"{"type":"Artboard","id":60,"name":"B","width":10,"height":10},
{"type":"Shape","id":61,"parentId":60},
{"type":"Animation","id":62,"name":"BX","duration":1},
{"type":"KeyedProperty","id":63,"parentId":62,"objectId":61,"property":"x"},
{"type":"Keyframe","id":64,"parentId":63,"time":0,"value":5},
{"type":"StateMachine","id":200,"name":"SM2"},
{"type":"NumberInput","id":201,"parentId":200,"value":0},
{"type":"StateMachineLayer","id":202,"parentId":200},
{"type":"BlendState1D","id":203,"parentId":202,"inputId":201},
{"type":"BlendAnimation","id":204,"parentId":203,"animationId":62,"value":0},
{"type":"AnimationState","id":205,"parentId":202,"animationId":10},
{"type":"StateMachine","id":210,"name":"Empty"},
{"type":"StateMachineLayer","id":211,"parentId":210},
{"type":"EntryState","id":212,"parentId":211}"#,
    );
    assert_eq!(names(&f, 0), ["SM", "Empty"]);
    assert_eq!(names(&f, 1), ["SM2"]);
}

#[test]
fn entry_and_any_are_never_transition_targets() {
    let t = |id, parent, target| {
        format!(
            r#"{{"type":"StateTransition","id":{id},"parentId":{parent},"targetId":{target},"duration":0}}"#
        )
    };
    let objs = [
        BASIC.to_owned(),
        ENTRY.to_owned(),
        t(121, 114, 115),
        t(122, 114, 113),
    ];
    let mut doc = vbie_format::from_bytes(json(&objs.join(",\n")).as_bytes())
        .unwrap()
        .0;
    // The readers refuse these targets; an editor document is not read.
    for o in &mut doc.objects {
        let target = match o.id() {
            120 => 111,
            121 => 112,
            _ => continue,
        };
        for p in o
            .properties
            .iter_mut()
            .filter(|p| p.key == props::TARGET_ID)
        {
            p.value = Value::Id(target);
        }
    }
    let f = File::from_document(&doc);
    let states = &f.artboards[0].state_machines[0].layers[0].states;
    assert_eq!(states[0].transitions[0].target, None);
    let left: Vec<_> = states[3].transitions.iter().map(|t| t.target).collect();
    assert_eq!(left, [None, Some(2)]);
}
