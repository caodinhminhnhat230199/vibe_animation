//! Instance behavior on the bounce fixture: draw cycle, errors, speed.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use std::sync::Arc;

use vbie_draw::{Command, Encoder, decode};
use vbie_runtime::{File, Fit, Instance, RuntimeError, Viewport};

const FIXTURE: &[u8] = include_bytes!("../../../../fixtures/bounce.vbie.json");
const VIEW: Viewport = Viewport {
    width: 200.0,
    height: 200.0,
    fit: Fit::Contain,
};

fn instance() -> Instance {
    Instance::new(Arc::new(File::from_json(FIXTURE).unwrap()), None, None).unwrap()
}

fn draw(i: &mut Instance, view: Viewport) -> Vec<Command> {
    let mut e = Encoder::new();
    i.draw(view, &mut e);
    decode(e.as_bytes()).unwrap()
}

fn defines(c: &[Command]) -> usize {
    c.iter()
        .filter(|c| matches!(c, Command::DefinePath { .. }))
        .count()
}

#[test]
fn first_draw_defines_paths_then_not() {
    let mut i = instance();
    assert_eq!(defines(&draw(&mut i, VIEW)), 1);
    assert_eq!(defines(&draw(&mut i, VIEW)), 0);
}

#[test]
fn invalidate_resends_paths() {
    let mut i = instance();
    draw(&mut i, VIEW);
    i.invalidate_paths();
    assert_eq!(defines(&draw(&mut i, VIEW)), 1);
}

#[test]
fn zero_view_draws_nothing() {
    let mut i = instance();
    let zero = Viewport {
        width: 0.0,
        height: 0.0,
        ..VIEW
    };
    let mut e = Encoder::new();
    i.draw(zero, &mut e);
    assert!(e.as_bytes().is_empty());
    assert_eq!(defines(&draw(&mut i, VIEW)), 1);
}

#[test]
fn draw_clears_the_encoder() {
    let mut i = instance();
    let mut e = Encoder::new();
    i.draw(VIEW, &mut e);
    let first = e.as_bytes().len();
    i.draw(VIEW, &mut e);
    assert!(e.as_bytes().len() < first);
}

#[test]
fn state_machine_not_supported() {
    let f = Arc::new(File::from_json(FIXTURE).unwrap());
    assert!(matches!(
        Instance::new(f, None, Some("sm")),
        Err(RuntimeError::NotSupported("state machine"))
    ));
}

#[test]
fn artboard_not_found() {
    let f = Arc::new(File::from_json(FIXTURE).unwrap());
    assert!(matches!(
        Instance::new(f.clone(), Some("Nope"), None),
        Err(RuntimeError::ArtboardNotFound(n)) if n == "Nope"
    ));
    assert!(Instance::new(f, Some("Main"), None).is_ok());
}

#[test]
fn no_artboard_and_bad_json() {
    let empty = br#"{"format":"vbie","version":{"major":0,"minor":1},"objects":[]}"#;
    let f = Arc::new(File::from_json(empty).unwrap());
    assert!(matches!(
        Instance::new(f, None, None),
        Err(RuntimeError::NoArtboard)
    ));
    assert!(matches!(
        File::from_json(b"nope"),
        Err(RuntimeError::Format(_))
    ));
}

#[test]
fn artboard_names_lists_all() {
    assert_eq!(File::from_json(FIXTURE).unwrap().artboard_names(), ["Main"]);
}

#[test]
fn advance_moves_box() {
    let mut i = instance();
    assert!(i.advance(0.5));
    let t = draw(&mut i, VIEW)
        .into_iter()
        .filter_map(|c| match c {
            Command::Transform(m) => Some(m),
            _ => None,
        })
        .nth(1)
        .unwrap();
    assert!((t.0[5] - 100.0).abs() < 1e-3);
    assert!(t.0[0].abs() < 1e-3 && (t.0[1] - 1.0).abs() < 1e-3);
}

#[test]
fn keyed_rect_width_changes_path() {
    let base = std::str::from_utf8(FIXTURE).unwrap();
    let extra = r#",
        {"type":"KeyedProperty","id":20,"parentId":6,"objectId":3,"property":"width"},
        {"type":"Keyframe","id":21,"parentId":20,"time":0,"value":1},
        {"type":"Keyframe","id":22,"parentId":20,"time":1,"value":99}
      ]
    }"#;
    let tail = base.rfind(']').unwrap();
    let json = format!("{}{extra}", base[..tail].trim_end());
    let frame = |bytes: &[u8]| {
        let mut i = Instance::new(Arc::new(File::from_json(bytes).unwrap()), None, None).unwrap();
        i.advance(0.5);
        vbie_draw::debug_dump(&draw(&mut i, VIEW))
    };
    let keyed = frame(json.as_bytes());
    assert!(keyed.contains("DEFINE_PATH 1 M -25.000 -25.000"), "{keyed}");
    assert_ne!(keyed, frame(FIXTURE));
}

#[test]
fn artboard_size_reports_first_artboard() {
    let f = File::from_json(FIXTURE).unwrap();
    assert_eq!(f.artboard_size(0), Some((200.0, 200.0)));
    assert_eq!(f.artboard_size(1), None);
}

fn frame_bytes(i: &mut Instance) -> Vec<u8> {
    let mut e = Encoder::new();
    i.draw(VIEW, &mut e);
    e.as_bytes().to_vec()
}

#[test]
fn speed_scales_time() {
    let base = std::str::from_utf8(FIXTURE).unwrap();
    let fast = base.replacen(
        r#""type": "Animation""#,
        r#""type": "Animation", "speed": 2"#,
        1,
    );
    assert_ne!(fast, base);
    let mut a = Instance::new(
        Arc::new(File::from_json(fast.as_bytes()).unwrap()),
        None,
        None,
    )
    .unwrap();
    a.advance(0.25);
    let mut b = instance();
    b.advance(0.5);
    assert_eq!(frame_bytes(&mut a), frame_bytes(&mut b));
}

#[test]
fn non_positive_speed_means_no_playback() {
    let base = std::str::from_utf8(FIXTURE).unwrap();
    for speed in ["0", "-1"] {
        let json = base.replacen(
            r#""type": "Animation""#,
            &format!(r#""type": "Animation", "speed": {speed}"#),
            1,
        );
        let f = Arc::new(File::from_json(json.as_bytes()).unwrap());
        let mut i = Instance::new(f, None, None).unwrap();
        assert!(!i.advance(0.5));
        assert_eq!(frame_bytes(&mut i), frame_bytes(&mut instance()));
    }
}

#[test]
fn dirty_geometry_survives_a_zero_view_draw() {
    let base = std::str::from_utf8(FIXTURE).unwrap();
    let extra = r#",
        {"type":"KeyedProperty","id":20,"parentId":6,"objectId":3,"property":"width"},
        {"type":"Keyframe","id":21,"parentId":20,"time":0,"value":1},
        {"type":"Keyframe","id":22,"parentId":20,"time":1,"value":99}
      ]
    }"#;
    let json = format!("{}{extra}", base[..base.rfind(']').unwrap()].trim_end());
    let mut i = Instance::new(
        Arc::new(File::from_json(json.as_bytes()).unwrap()),
        None,
        None,
    )
    .unwrap();
    draw(&mut i, VIEW);
    i.advance(0.5);
    let zero = Viewport {
        width: 0.0,
        height: 0.0,
        ..VIEW
    };
    let mut e = Encoder::new();
    i.draw(zero, &mut e);
    assert!(e.as_bytes().is_empty());
    assert!(
        draw(&mut i, VIEW)
            .iter()
            .any(|c| matches!(c, Command::UpdatePath { .. }))
    );
}

#[test]
fn jpeg_asset_is_emitted_without_exif() {
    // SOI, JFIF, APP1 Exif (dropped), DQT, SOF0 1 × 1, SOS, EOI: 50 bytes in, 38 out.
    let json = br#"{"format":"vbie","version":{"major":1,"minor":0},"minRuntime":{"major":1,"minor":0},"objects":[
      {"type":"Artboard","id":1,"name":"A","width":10,"height":10},
      {"type":"ImageAsset","id":2,"mime":"jpeg","bytes":"/9j/4AAHSkZJRgD/4QAKRXhpZgAAAAD/2wAEAAD/wAALCAABAAEBAREA/9oAAhEi/9k="},
      {"type":"Image","id":3,"parentId":1,"width":4,"height":4,"assetId":2}]}"#;
    let mut i = Instance::new(Arc::new(File::from_json(json).unwrap()), None, None).unwrap();
    let cmds = draw(&mut i, VIEW);
    let bytes = cmds
        .iter()
        .find_map(|c| match c {
            Command::DefineImage { bytes, .. } => Some(bytes.clone()),
            _ => None,
        })
        .unwrap();
    let want = [
        0xFF, 0xD8, 0xFF, 0xE0, 0, 7, b'J', b'F', b'I', b'F', 0, 0xFF, 0xDB, 0, 4, 0, 0, 0xFF,
        0xC0, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0, 0xFF, 0xDA, 0, 2, 0x11, 0x22, 0xFF, 0xD9,
    ];
    assert_eq!(bytes, want);
}
