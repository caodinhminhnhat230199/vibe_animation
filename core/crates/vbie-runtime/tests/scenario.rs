//! Scenario conformance (plan Call 12): each `fixtures/scenarios/<name>.json` drives a
//! state machine with inputs and pointers; every frame is drawn standalone and every
//! drain checked. Goldens: `fixtures/golden-scenario/<name>/NN.{bin,txt}`, the bytes the
//! TS and Dart runners must reproduce. Run with `VBIE_UPDATE_GOLDEN=1` to (re)write them.

#![allow(clippy::unwrap_used, clippy::expect_used)] // helpers below are not #[test] fns

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use vbie_draw::{Encoder, debug_dump, decode};
use vbie_runtime::{Event, File, Fit, Instance, PointerKind, Viewport};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

fn events(v: Option<&Value>) -> Vec<Event> {
    let list = v.map_or(&[][..], |v| v.as_array().expect("events: array"));
    list.iter()
        .map(|e| Event {
            name: e["name"].as_str().unwrap().into(),
            payload: e["payload"].as_str().unwrap().into(),
        })
        .collect()
}

/// Runs one action; `false` when the instance refused it.
fn act(inst: &mut Instance, a: &Value) -> bool {
    let f = |k: &str| a.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    if let Some(kind) = a.get("pointer").and_then(Value::as_str) {
        let kind = match kind {
            "down" => PointerKind::Down,
            "up" => PointerKind::Up,
            "move" => PointerKind::Move,
            "leave" => PointerKind::Leave,
            other => panic!("pointer kind {other:?}"),
        };
        inst.pointer(kind, f("x"), f("y"))
    } else if let Some(name) = a.get("setBool").and_then(Value::as_str) {
        inst.set_bool(name, a["value"].as_bool().unwrap())
    } else if let Some(name) = a.get("setNumber").and_then(Value::as_str) {
        inst.set_number(name, a["value"].as_f64().unwrap() as f32)
    } else if let Some(name) = a.get("fireTrigger").and_then(Value::as_str) {
        inst.fire_trigger(name)
    } else if let Some(code) = a.get("key").and_then(Value::as_str) {
        inst.key(code, a.get("down").and_then(Value::as_bool).unwrap_or(true))
    } else {
        panic!("unknown action {a}")
    }
}

/// The protocol: frame `00` after creation, then one frame per step. Each frame is
/// drawn after `invalidate_paths`, and each drain must equal the expected events.
fn run(name: &str) -> Vec<Vec<u8>> {
    let path = fixtures().join(format!("scenarios/{name}.json"));
    let s: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let bytes = std::fs::read(fixtures().join(s["fixture"].as_str().unwrap())).unwrap();
    let file = Arc::new(File::from_bytes(&bytes).unwrap());
    let mut inst = Instance::new(
        file,
        s.get("artboard").and_then(Value::as_str),
        s.get("stateMachine").and_then(Value::as_str),
    )
    .unwrap();
    let v = &s["view"];
    let view = Viewport {
        width: v["width"].as_f64().unwrap() as f32,
        height: v["height"].as_f64().unwrap() as f32,
        fit: match v["fit"].as_str().unwrap() {
            "contain" => Fit::Contain,
            "cover" => Fit::Cover,
            "fill" => Fit::Fill,
            other => panic!("fit {other:?}"),
        },
    };
    let frame = |inst: &mut Instance| {
        inst.invalidate_paths();
        let mut enc = Encoder::new();
        inst.draw(view, &mut enc);
        enc.as_bytes().to_vec()
    };
    let mut out = vec![frame(&mut inst)];
    assert_eq!(
        inst.drain_events(),
        events(s.get("initialEvents")),
        "{name} 00"
    );
    let steps = s["steps"].as_array().unwrap();
    for (i, step) in steps.iter().enumerate().map(|(i, s)| (i + 1, s)) {
        if let Some(actions) = step.get("actions") {
            for a in actions.as_array().unwrap() {
                assert!(act(&mut inst, a), "{name} step {i}: {a} failed");
            }
        }
        let dt = step.get("advance").and_then(Value::as_f64).unwrap_or(0.0);
        inst.advance(dt as f32);
        out.push(frame(&mut inst));
        assert_eq!(
            inst.drain_events(),
            events(step.get("events")),
            "{name} step {i}"
        );
    }
    out
}

/// The scenario names: every `fixtures/scenarios/*.json`, sorted.
fn scenarios() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures().join("scenarios"))
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().into_string().unwrap();
            name.strip_suffix(".json").map(str::to_owned)
        })
        .collect();
    names.sort();
    names
}

#[test]
fn scenarios_match_goldens() {
    let update = std::env::var_os("VBIE_UPDATE_GOLDEN").is_some_and(|v| v == "1");
    let names = scenarios();
    assert!(names.contains(&"button".to_owned()));
    for name in &names {
        let frames = run(name);
        let dir = fixtures().join("golden-scenario").join(name);
        if update {
            // The PNGs are rewritten next by `vbie-raster`'s golden_img (fixtures/README.md).
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
        } else {
            let mut files: Vec<String> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            files.sort();
            let mut want: Vec<String> = (0..frames.len())
                .flat_map(|i| ["bin", "png", "txt"].map(|x| format!("{i:02}.{x}")))
                .collect();
            want.sort();
            assert_eq!(files, want, "{name}: golden-scenario files");
        }
        for (i, bytes) in frames.iter().enumerate() {
            let text = debug_dump(&decode(bytes).unwrap());
            let (bin, txt) = (
                dir.join(format!("{i:02}.bin")),
                dir.join(format!("{i:02}.txt")),
            );
            if update {
                std::fs::write(&bin, bytes).unwrap();
                std::fs::write(&txt, &text).unwrap();
            } else {
                assert_eq!(
                    std::fs::read_to_string(&txt).unwrap(),
                    text,
                    "{name}/{i:02}"
                );
                assert!(std::fs::read(&bin).unwrap() == *bytes, "{name}/{i:02}.bin");
            }
        }
    }
}
