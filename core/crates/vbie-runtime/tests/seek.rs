//! Posed reads (`Instance::value`, `File::animation_index`) and delta draws after `seek`.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use std::sync::Arc;

use vbie_draw::{Command, Encoder, decode};
use vbie_runtime::animation::KeyValue;
use vbie_runtime::{File, Fit, Instance, Viewport};
use vbie_schema::props;

const VIEW: Viewport = Viewport {
    width: 200.0,
    height: 200.0,
    fit: Fit::Contain,
};

fn file(name: &str) -> Arc<File> {
    let path = format!(
        "{}/../../../fixtures/{name}.vbie.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Arc::new(File::from_json(&std::fs::read(path).unwrap()).unwrap())
}

fn draw(i: &mut Instance) -> Vec<Command> {
    let mut e = Encoder::new();
    i.draw(VIEW, &mut e);
    decode(e.as_bytes()).unwrap()
}

fn float(v: Option<KeyValue>) -> f32 {
    match v {
        Some(KeyValue::Float(f)) => f,
        other => panic!("not a float: {other:?}"),
    }
}

#[test]
fn value_reads_the_posed_slot() {
    let mut i = Instance::new(file("bounce"), None, None).unwrap();
    assert!(i.seek(Some(0), 0.5));
    assert!((float(i.value(2, props::Y)) - 100.0).abs() < 1e-3);
    assert!((float(i.value(2, props::ROTATION)) - 1.570_796_4).abs() < 1e-3);
    assert_eq!(i.value(5, props::COLOR), Some(KeyValue::Color(0xFF3B_5BDB)));
    assert_eq!(i.value(2, props::NAME), None);
    assert_eq!(i.value(99, props::X), None);
    assert!(i.seek(None, 0.5));
    assert_eq!(float(i.value(2, props::Y)), 40.0);
}

#[test]
fn animation_index_maps_ids() {
    let bounce = file("bounce");
    assert_eq!(bounce.animation_index(0, 6), Some(0));
    assert_eq!(bounce.animation_index(0, 2), None);
    assert_eq!(bounce.animation_index(1, 6), None);
    assert_eq!(file("kitchen-sink").animation_index(0, 209), Some(0));
}

#[test]
fn seek_within_an_animation_sends_only_updates() {
    let has = |c: &[Command], f: fn(&Command) -> bool| c.iter().any(f);
    let image = |c: &Command| matches!(c, Command::DefineImage { .. });
    let define = |c: &Command| matches!(c, Command::DefinePath { .. });
    let mut i = Instance::new(file("kitchen-sink"), None, None).unwrap();
    let first = draw(&mut i);
    assert!(has(&first, image) && has(&first, define));

    assert!(i.seek(Some(0), 0.25));
    let c = draw(&mut i);
    assert!(!has(&c, image) && !has(&c, define));
    let updated: Vec<u32> = c
        .iter()
        .filter_map(|c| match c {
            Command::UpdatePath { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    assert!(
        updated.contains(&35) && updated.contains(&36),
        "{updated:?}"
    );

    assert!(i.seek(None, 0.0));
    let c = draw(&mut i);
    assert!(has(&c, define) && !has(&c, image));
}
