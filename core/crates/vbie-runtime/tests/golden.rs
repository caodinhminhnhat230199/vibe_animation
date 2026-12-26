//! Golden draw lists for every fixture; the contract for the TS and Dart decoders.
//!
//! `t####`: a fresh instance advanced by the time. `s####`: one instance drawn at
//! each time in order, so later frames carry no path definitions.
//! Run with `VBIE_UPDATE_GOLDEN=1` to (re)write the files.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use std::path::PathBuf;
use std::sync::Arc;

use vbie_draw::{Command, Encoder, debug_dump, decode};
use vbie_format::{read_json, write_binary, write_json};
use vbie_runtime::{File, Fit, Instance, Viewport};

const FIXTURES: &[&str] = &[
    "bounce",
    "groups",
    "shapes",
    "paint",
    "clip",
    "images",
    "image-minification",
    "effects",
    "layer-effects",
    "multi-effects",
    "animation",
    "kitchen-sink",
    "loading-success",
    "button",
    "masks",
    "text",
    "text-path",
    "rig-skin",
    "rig-ik",
    "mesh-rig",
    "mesh-image-arm",
    "components-vm",
    "auto-layout",
    "lock-toggle",
];
const TIMES: [f32; 4] = [0.0, 0.25, 0.5, 1.0];
/// `(fixture, artboard, golden dir)` drawn besides each fixture's first artboard,
/// so the goldens exercise artboard selection.
const ARTBOARDS: &[(&str, &str, &str)] = &[("kitchen-sink", "B", "kitchen-sink-B")];

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

fn json(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(format!("{name}.vbie.json"))).unwrap()
}

fn draw(inst: &mut Instance, file: &File, artboard: usize) -> Vec<u8> {
    let (width, height) = file.artboard_size(artboard).unwrap();
    let view = Viewport {
        width,
        height,
        fit: Fit::Contain,
    };
    let mut enc = Encoder::new();
    inst.draw(view, &mut enc);
    enc.as_bytes().to_vec()
}

/// `(stem, draw-list bytes)` for every `t####` then every `s####` frame of
/// `artboard` (`None`: the first one).
fn frames(bytes: &[u8], artboard: Option<&str>) -> Vec<(String, Vec<u8>)> {
    let file = Arc::new(File::from_bytes(bytes).unwrap());
    let index = artboard.map_or(0, |a| {
        file.artboard_names().iter().position(|n| *n == a).unwrap()
    });
    let stem = |p: char, t: f32| format!("{p}{:04}", (t * 1000.0).round() as u32);
    let new = || Instance::new(file.clone(), artboard, None).unwrap();
    let mut out = Vec::new();
    for t in TIMES {
        let mut inst = new();
        inst.advance(t);
        out.push((stem('t', t), draw(&mut inst, &file, index)));
    }
    let mut inst = new();
    let mut prev = 0.0;
    for t in TIMES {
        inst.advance(t - prev);
        prev = t;
        out.push((stem('s', t), draw(&mut inst, &file, index)));
    }
    out
}

#[test]
fn fixtures_match_goldens() {
    let update = std::env::var_os("VBIE_UPDATE_GOLDEN").is_some_and(|v| v == "1");
    let cases = FIXTURES
        .iter()
        .map(|&n| (n, None, n))
        .chain(ARTBOARDS.iter().map(|&(n, a, d)| (n, Some(a), d)));
    for (name, artboard, dir) in cases {
        let dir = fixtures().join("golden").join(dir);
        for (stem, bytes) in frames(&json(name), artboard) {
            let text = debug_dump(&decode(&bytes).unwrap());
            let (bin, txt) = (
                dir.join(format!("{stem}.bin")),
                dir.join(format!("{stem}.txt")),
            );
            if update {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(&bin, &bytes).unwrap();
                std::fs::write(&txt, &text).unwrap();
            } else {
                assert_eq!(
                    std::fs::read_to_string(&txt).unwrap(),
                    text,
                    "{name}/{stem}.txt"
                );
                assert_eq!(std::fs::read(&bin).unwrap(), bytes, "{name}/{stem}.bin");
            }
        }
    }
}

#[test]
fn binary_draws_like_json() {
    for name in FIXTURES {
        let json = json(name);
        let bin = write_binary(&read_json(&json).unwrap().0);
        assert_eq!(frames(&bin, None), frames(&json, None), "{name}");
    }
}

#[test]
fn fixtures_are_canonical() {
    for name in FIXTURES {
        let text = String::from_utf8(json(name)).unwrap();
        assert_eq!(
            write_json(&read_json(text.as_bytes()).unwrap().0),
            text,
            "{name}"
        );
    }
}

fn opcode(c: &Command) -> u8 {
    match c {
        Command::DefinePath { .. } => 0x01,
        Command::Save => 0x02,
        Command::Restore => 0x03,
        Command::Transform(_) => 0x04,
        Command::FillSolid { .. } => 0x05,
        Command::UpdatePath { .. } => 0x06,
        Command::FreePath { .. } => 0x07,
        Command::ClipPath { .. } => 0x08,
        Command::FillLinear { .. } => 0x09,
        Command::FillRadial { .. } => 0x0A,
        Command::Stroke { .. } => 0x0B,
        Command::LayerBegin { .. } => 0x0C,
        Command::LayerEnd => 0x0D,
        Command::DefineImage { .. } => 0x0E,
        Command::Image { .. } => 0x0F,
        Command::MaskBegin(_) => 0x10,
        Command::MaskContent => 0x11,
        Command::MaskEnd => 0x12,
        Command::EffectBegin { .. } => 0x13,
        Command::Vertices { .. } => 0x14,
        Command::EffectStackBegin { .. } => 0x15,
    }
}

#[test]
fn kitchen_sink_uses_every_opcode() {
    let mut seen = std::collections::BTreeSet::new();
    for (stem, bytes) in frames(&json("kitchen-sink"), None) {
        if stem == "t0000" || stem.starts_with('s') {
            seen.extend(decode(&bytes).unwrap().iter().map(opcode));
        }
    }
    assert_eq!(seen, (0x01..=0x0F).collect());
}

#[test]
fn kitchen_sink_sequence_carries_base_and_effect_updates() {
    // The keyed Vertex x under a trimmed Stroke updates two paths per frame.
    // Path 35 is the keyed PointsPath, 36 its trimmed Stroke's effect path.
    let (_, bytes) = frames(&json("kitchen-sink"), None)
        .into_iter()
        .find(|(stem, _)| stem == "s0250")
        .unwrap();
    let updated: Vec<u32> = decode(&bytes)
        .unwrap()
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
}
