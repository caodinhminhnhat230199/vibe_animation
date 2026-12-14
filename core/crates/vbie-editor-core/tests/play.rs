//! Preview play session (`Editor::play_*`) and compound-built button parity.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use std::path::PathBuf;
use vbie_draw::{Command as DrawCmd, decode};
use vbie_editor_core::{Editor, parse_commands};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

fn open(name: &str) -> Editor {
    let bytes = std::fs::read(fixtures().join(format!("{name}.vbie.json"))).unwrap();
    Editor::open(&bytes).unwrap()
}

fn replay_scenario(e: &mut Editor) {
    let text = std::fs::read_to_string(fixtures().join("scenarios/button.json")).unwrap();
    let scenario: Value = serde_json::from_str(&text).unwrap();
    let steps = scenario["steps"].as_array().unwrap();
    for (i, step) in steps.iter().enumerate() {
        if let Some(actions) = step["actions"].as_array() {
            for a in actions {
                if let Some(p) = a["pointer"].as_str() {
                    let kind = match p {
                        "down" => 0,
                        "up" => 1,
                        "move" => 2,
                        "leave" => 3,
                        other => panic!("unexpected pointer {other}"),
                    };
                    let x = a["x"].as_f64().unwrap_or(0.0) as f32;
                    let y = a["y"].as_f64().unwrap_or(0.0) as f32;
                    assert!(e.play_pointer(kind, x, y).unwrap());
                } else if let Some(trig) = a["fireTrigger"].as_str() {
                    assert!(e.play_fire_trigger(trig).unwrap());
                }
            }
        }
        let dt = step["advance"].as_f64().unwrap() as f32;
        e.play_advance(dt).unwrap();
        e.play_draw().unwrap();
        let events: Value = serde_json::from_str(&e.play_events().unwrap()).unwrap();
        assert_eq!(events, step["events"], "step {i}");
        if i == 1 {
            let inputs: Value = serde_json::from_str(&e.play_inputs().unwrap()).unwrap();
            assert_eq!(
                inputs,
                json!([
                    { "name": "hover", "type": "bool", "value": true },
                    { "name": "pressed", "type": "bool", "value": false },
                    { "name": "success", "type": "trigger" }
                ])
            );
        }
    }
}

#[test]
fn play_follows_the_button_scenario() {
    let mut e = open("button");
    e.play_start(58).unwrap();
    assert!(e.play_draw().unwrap() > 0);
    let cmds = decode(e.draw_list()).unwrap();
    assert!(cmds.iter().any(|c| matches!(c, DrawCmd::DefinePath { .. })));
    assert_eq!(e.play_events().unwrap(), "[]");
    assert_eq!(e.play_current_states().unwrap(), vec![Some(65)]);
    replay_scenario(&mut e);
}

#[test]
fn compound_script_builds_a_button_that_plays_the_same() {
    let script: Vec<Value> = serde_json::from_str(include_str!("button-sm.commands.json")).unwrap();
    let mut e = Editor::new();
    let initial = e.document().clone();
    for (i, batch) in script.iter().enumerate() {
        let cmds = parse_commands(&batch["commands"].to_string()).unwrap();
        let created: Vec<u32> = serde_json::from_value(batch["created"].clone()).unwrap();
        assert_eq!(e.apply(&cmds), Ok(created), "batch {i}");
    }
    vbie_format::validate(&mut e.document().clone()).unwrap();
    e.play_start(58).unwrap();
    assert!(e.play_draw().unwrap() > 0);
    replay_scenario(&mut e);
    e.play_stop();
    for _ in 0..script.len() {
        assert_eq!(e.undo(), Ok(true));
    }
    assert_eq!(e.document(), &initial);
}

#[test]
fn session_lifecycle() {
    let mut e = open("button");
    let before = e.play_advance(0.1).unwrap_err();
    assert_eq!(before.code(), "notPlaying");
    assert_eq!(before.to_string(), "no preview is running");

    e.play_start(58).unwrap();
    assert!(e.playing());
    e.apply(&parse_commands(r#"[{"op":"set","id":2,"key":"name","value":"B"}]"#).unwrap())
        .unwrap();
    assert!(!e.playing());
    assert_eq!(e.play_draw().unwrap_err().code(), "notPlaying");

    assert_eq!(e.play_start(2).unwrap_err().code(), "notStateMachine");
    assert_eq!(e.play_start(99).unwrap_err().code(), "unknownId");

    e.apply(&parse_commands(r#"[{"op":"addStateMachine","name":"Button"}]"#).unwrap())
        .unwrap();
    let dup = e.play_start(58).unwrap_err();
    assert_eq!(dup.code(), "badCommand");
    assert_eq!(
        dup.to_string(),
        r#"bad command: another state machine is also named "Button""#
    );
    assert!(e.undo().unwrap());

    e.play_start(58).unwrap();
    let bad_ptr = e.play_pointer(7, 0.0, 0.0).unwrap_err();
    assert_eq!(bad_ptr.code(), "badCommand");
    assert_eq!(bad_ptr.to_string(), "bad command: unknown pointer kind 7");
    assert_eq!(e.play_set_bool("nope", true), Ok(false));
    assert_eq!(e.play_set_number("nope", 1.0), Ok(false));
    assert_eq!(e.play_fire_trigger("nope"), Ok(false));
    e.play_stop();
    assert!(!e.playing());

    e.play_start(58).unwrap();
    assert!(e.undo().unwrap());
    assert!(!e.playing());
}

#[test]
fn play_does_not_disturb_the_editor_draw() {
    let mut e = open("button");
    e.draw(None, 0.0).unwrap();
    let a = e.draw_list().to_vec();
    e.play_start(58).unwrap();
    e.play_draw().unwrap();
    e.play_stop();
    e.invalidate_draw();
    e.draw(None, 0.0).unwrap();
    assert_eq!(e.draw_list(), a.as_slice());
}
