//! The draw list v1 contract golden: P1c's TS and Dart decoders replay it.
#![allow(clippy::unwrap_used)]
use std::collections::HashSet;
use std::path::PathBuf;
use vbie_draw::*;

fn stop(position: f32, argb: u32) -> GradientStop {
    GradientStop { position, argb }
}

fn build() -> Vec<u8> {
    let mut e = Encoder::new();
    let curve = Path {
        verbs: vec![Verb::Move, Verb::Line, Verb::Cubic, Verb::Close],
        points: vec![[0., 0.], [10., 0.], [10., 5.], [5., 10.], [0., 10.]],
    };
    e.define_path(1, &curve);
    e.define_path(2, &Path::rect(20., 10.));
    e.update_path(2, &Path::rect(30., 10.));
    e.define_image(1, ImageMime::Png, &[0x89, 0x50, 0x4e, 0x47]);
    e.define_image(2, ImageMime::Jpeg, &[0xff, 0xd8, 0xff]);
    e.save();
    e.transform(Mat2D([1., 0., 0., 1., 10., 20.]));
    e.clip_path(2, FillRule::EvenOdd, Mat2D([1., 0., 0., 1., 0.5, -0.5]));
    e.layer_begin(0.5, BlendMode::Normal);
    e.fill_solid(1, 0x80ff0000, FillRule::NonZero);
    e.fill_linear(
        1,
        FillRule::NonZero,
        [0., 0.],
        [10., 0.],
        &[stop(0., 0xffff0000), stop(1., 0x800000ff)],
    );
    let three = [stop(0., 0xffffffff), stop(0.5, 0xff00ff00), stop(1., 0)];
    e.fill_radial(1, FillRule::EvenOdd, [5., 5.], 5., &three);
    let two = vec![stop(0., 0xffff0000), stop(1., 0x800000ff)];
    let style = |thickness, cap, join, miter_limit| StrokeStyle {
        thickness,
        cap,
        join,
        miter_limit,
    };
    e.stroke(
        1,
        &style(2., StrokeCap::Butt, StrokeJoin::Miter, 4.),
        &Paint::Solid(0xff000000),
    );
    e.stroke(
        1,
        &style(1.5, StrokeCap::Round, StrokeJoin::Round, 4.),
        &Paint::Linear {
            start: [0., 0.],
            end: [10., 0.],
            stops: two,
        },
    );
    e.stroke(
        1,
        &style(3., StrokeCap::Square, StrokeJoin::Bevel, 10.),
        &Paint::Radial {
            center: [5., 5.],
            radius: 5.,
            stops: three.to_vec(),
        },
    );
    e.image(1, [-5., -5., 10., 10.], 0.75);
    e.image(2, [0., 0., 4., 3.], 1.);
    for v in 1..=11 {
        e.layer_begin(1., BlendMode::from_u8(v).unwrap());
        e.layer_end();
    }
    for mode in [
        DrawMaskMode::Alpha,
        DrawMaskMode::Luminance,
        DrawMaskMode::AlphaInverted,
        DrawMaskMode::LuminanceInverted,
    ] {
        e.mask_begin(mode);
        e.mask_content();
        e.mask_end();
    }
    e.layer_end();
    e.restore();
    e.free_path(1);
    e.as_bytes().to_vec()
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures/golden/contract")
        .join(name)
}

#[test]
fn contract_matches_golden() {
    let bin = build();
    let txt = debug_dump(&decode(&bin).unwrap());
    if std::env::var("VBIE_UPDATE_GOLDEN").is_ok() {
        std::fs::create_dir_all(golden("")).unwrap();
        std::fs::write(golden("drawlist.bin"), &bin).unwrap();
        std::fs::write(golden("drawlist.txt"), &txt).unwrap();
    }
    let want_bin = std::fs::read(golden("drawlist.bin")).unwrap();
    let want_txt = std::fs::read_to_string(golden("drawlist.txt")).unwrap();
    assert_eq!(bin, want_bin);
    assert_eq!(txt, want_txt);
    assert_eq!(debug_dump(&decode(&want_bin).unwrap()), want_txt);
}

fn golden_commands() -> Vec<Command> {
    decode(&std::fs::read(golden("drawlist.bin")).unwrap()).unwrap()
}

#[test]
fn contract_covers_everything() {
    let mut ops = HashSet::new();
    let mut verbs = HashSet::new();
    let mut rules = HashSet::new();
    let mut caps = HashSet::new();
    let mut joins = HashSet::new();
    let mut paints = HashSet::new();
    let mut blends = HashSet::new();
    let mut mimes = HashSet::new();
    let mut mask_modes = HashSet::new();
    let mut argbs = Vec::new();
    for cmd in golden_commands() {
        let mut paint_kind = |p: &Paint| {
            paints.insert(match p {
                Paint::Solid(_) => 0,
                Paint::Linear { .. } => 1,
                Paint::Radial { .. } => 2,
            });
        };
        let op: u8 = match &cmd {
            Command::DefinePath { path, .. } | Command::UpdatePath { path, .. } => {
                verbs.extend(path.verbs.iter().map(|v| *v as u8));
                if matches!(cmd, Command::DefinePath { .. }) {
                    0x01
                } else {
                    0x06
                }
            }
            Command::Save => 0x02,
            Command::Restore => 0x03,
            Command::Transform(_) => 0x04,
            Command::FillSolid { argb, rule, .. } => {
                argbs.push(*argb);
                rules.insert(*rule as u8);
                0x05
            }
            Command::FreePath { .. } => 0x07,
            Command::ClipPath { rule, .. } => {
                rules.insert(*rule as u8);
                0x08
            }
            Command::FillLinear { rule, stops, .. } => {
                rules.insert(*rule as u8);
                argbs.extend(stops.iter().map(|s| s.argb));
                0x09
            }
            Command::FillRadial { rule, stops, .. } => {
                rules.insert(*rule as u8);
                argbs.extend(stops.iter().map(|s| s.argb));
                0x0A
            }
            Command::Stroke { style, paint, .. } => {
                caps.insert(style.cap as u8);
                joins.insert(style.join as u8);
                paint_kind(paint);
                0x0B
            }
            Command::LayerBegin { blend, .. } => {
                blends.insert(*blend as u8);
                0x0C
            }
            Command::LayerEnd => 0x0D,
            Command::DefineImage { mime, .. } => {
                mimes.insert(*mime as u8);
                0x0E
            }
            Command::Image { .. } => 0x0F,
            Command::MaskBegin(mode) => {
                mask_modes.insert(*mode as u8);
                0x10
            }
            Command::MaskContent => 0x11,
            Command::MaskEnd => 0x12,
            Command::EffectBegin { .. } => 0x13,
            Command::Vertices { .. } => 0x14,
            Command::EffectStackBegin { .. } => 0x15,
        };
        ops.insert(op);
    }
    assert_eq!(ops, (1..=0x12).collect());
    assert_eq!(verbs.len(), 4);
    assert_eq!(rules.len(), 2);
    assert_eq!(caps.len(), 3);
    assert_eq!(joins.len(), 3);
    assert_eq!(paints.len(), 3);
    assert_eq!(blends.len(), 12);
    assert_eq!(mimes.len(), 2);
    assert_eq!(mask_modes.len(), 4);
    assert!(argbs.iter().any(|a| !matches!(a >> 24, 0x00 | 0xff)));
}

#[test]
fn contract_prefixes_never_panic() {
    let bin = std::fs::read(golden("drawlist.bin")).unwrap();
    for n in 0..=bin.len() {
        let _ = decode(&bin[..n]);
    }
}

#[test]
fn effect_stack_round_trip_and_bounds() {
    use vbie_draw::{BlendMode, DecodeError, DrawEffectItem, DrawEffectKind, Encoder, debug_dump};
    let items = [
        DrawEffectItem {
            kind: DrawEffectKind::DropShadow,
            sigma: 6.0,
            offset_x: 2.0,
            offset_y: 4.0,
            spread: 1.0,
            color: 0x80000000,
        },
        DrawEffectItem {
            kind: DrawEffectKind::OuterGlow,
            sigma: 10.0,
            offset_x: 0.0,
            offset_y: 0.0,
            spread: 0.0,
            color: 0xFF00DFFF,
        },
    ];
    let mut enc = Encoder::new();
    enc.effect_stack_begin(0.9, BlendMode::Normal, &items);
    enc.layer_end();
    let decoded = decode(enc.as_bytes()).unwrap();
    assert_eq!(
        decoded[0],
        Command::EffectStackBegin {
            opacity: 0.9,
            blend: BlendMode::Normal,
            effects: items.to_vec(),
        }
    );
    let dump = debug_dump(&decoded);
    assert!(dump.contains("EFFECT_STACK_BEGIN 0.900 normal 2 (dropShadow"));
    assert!(dump.contains("(outerGlow"));

    // Invalid count (0 or > 8) is rejected cleanly.
    let mut bad = enc.as_bytes().to_vec();
    bad[6] = 0;
    assert!(matches!(
        decode(&bad),
        Err(DecodeError::UnknownValue {
            field: "effect_count",
            value: 0,
            ..
        })
    ));
    bad[6] = 9;
    assert!(matches!(
        decode(&bad),
        Err(DecodeError::UnknownValue {
            field: "effect_count",
            value: 9,
            ..
        })
    ));
}
