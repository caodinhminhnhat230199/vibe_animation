use super::*;
use crate::Encoder;

fn sample() -> (Vec<u8>, Vec<Command>) {
    let mut path = Path::rect(100.0, 50.0);
    path.verbs.push(Verb::Cubic);
    path.points.extend([[1.5, 2.5], [3.5, 4.5], [5.5, 6.5]]);
    let m = Mat2D::from_trs(100.0, 40.0, 0.3, 1.0, 2.0);
    let mut e = Encoder::new();
    e.define_path(1, &path);
    e.save();
    e.transform(m);
    e.fill_solid(1, 0xff3b5bdb, FillRule::EvenOdd);
    e.restore();
    let sp = Path {
        verbs: vec![Verb::Move, Verb::Line],
        points: vec![[1.0, 2.0], [3.0, 4.0]],
    };
    let stops = [
        GradientStop {
            position: 0.0,
            argb: 0xffffffff,
        },
        GradientStop {
            position: 0.5,
            argb: 0xff00ff00,
        },
        GradientStop {
            position: 1.0,
            argb: 0x00000000,
        },
    ];
    let style = StrokeStyle {
        thickness: 2.0,
        cap: StrokeCap::Square,
        join: StrokeJoin::Round,
        miter_limit: 4.0,
    };
    e.update_path(1, &sp);
    e.clip_path(1, FillRule::EvenOdd, m);
    e.fill_linear(1, FillRule::NonZero, [0., 0.], [10., 0.], &stops);
    e.fill_radial(1, FillRule::EvenOdd, [5., 5.], 5.0, &stops);
    e.stroke(1, &style, &Paint::Solid(0xff000000));
    e.stroke(
        1,
        &style,
        &Paint::Linear {
            start: [0., 0.],
            end: [10., 0.],
            stops: stops.to_vec(),
        },
    );
    e.stroke(
        1,
        &style,
        &Paint::Radial {
            center: [5., 5.],
            radius: 5.0,
            stops: stops.to_vec(),
        },
    );
    e.free_path(1);
    let cmds = vec![
        Command::DefinePath { id: 1, path },
        Command::Save,
        Command::Transform(m),
        Command::FillSolid {
            path_id: 1,
            argb: 0xff3b5bdb,
            rule: FillRule::EvenOdd,
        },
        Command::Restore,
        Command::UpdatePath { id: 1, path: sp },
        Command::ClipPath {
            path_id: 1,
            rule: FillRule::EvenOdd,
            matrix: m,
        },
        Command::FillLinear {
            path_id: 1,
            rule: FillRule::NonZero,
            start: [0., 0.],
            end: [10., 0.],
            stops: stops.to_vec(),
        },
        Command::FillRadial {
            path_id: 1,
            rule: FillRule::EvenOdd,
            center: [5., 5.],
            radius: 5.0,
            stops: stops.to_vec(),
        },
        Command::Stroke {
            path_id: 1,
            style,
            paint: Paint::Solid(0xff000000),
        },
        Command::Stroke {
            path_id: 1,
            style,
            paint: Paint::Linear {
                start: [0., 0.],
                end: [10., 0.],
                stops: stops.to_vec(),
            },
        },
        Command::Stroke {
            path_id: 1,
            style,
            paint: Paint::Radial {
                center: [5., 5.],
                radius: 5.0,
                stops: stops.to_vec(),
            },
        },
        Command::FreePath { id: 1 },
    ];
    (e.as_bytes().to_vec(), cmds)
}

#[test]
fn encode_decode_roundtrip() {
    let (bytes, cmds) = sample();
    assert_eq!(decode(&bytes).unwrap(), cmds);
}

#[test]
fn decode_empty() {
    assert_eq!(decode(&[]).unwrap(), vec![]);
}

#[test]
fn decode_truncated() {
    let mut e = Encoder::new();
    e.transform(Mat2D::IDENTITY);
    let bytes = e.as_bytes();
    let err = decode(&bytes[..bytes.len() - 1]).unwrap_err();
    assert!(matches!(err, DecodeError::Truncated { .. }));
}

#[test]
fn decode_truncated_in_every_prefix() {
    let (bytes, _) = sample();
    for n in 1..bytes.len() {
        // Must never panic; a prefix is either valid or a typed error.
        let _ = decode(&bytes[..n]);
    }
}

#[test]
fn decode_unknown_opcode() {
    assert_eq!(
        decode(&[0x7f]),
        Err(DecodeError::UnknownOpcode {
            offset: 0,
            opcode: 0x7f
        })
    );
}

#[test]
fn decode_unknown_verb() {
    let bytes = [0x01, 1, 0, 0, 0, 1, 0, 0, 0, 9];
    assert_eq!(
        decode(&bytes),
        Err(DecodeError::UnknownVerb { offset: 9, verb: 9 })
    );
}

#[test]
fn decode_unknown_fill_rule() {
    let bytes = [0x05, 0, 0, 0, 0, 0, 0, 0, 0, 2];
    assert_eq!(
        decode(&bytes),
        Err(DecodeError::UnknownFillRule { offset: 9, rule: 2 })
    );
}

#[test]
fn decode_huge_counts_do_not_allocate_or_panic() {
    let verbs = [0x01, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
    assert!(matches!(decode(&verbs), Err(DecodeError::Truncated { .. })));
    let points = [0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
    assert!(matches!(
        decode(&points),
        Err(DecodeError::Truncated { .. })
    ));
}

#[test]
fn roundtrip_v1_paths_and_paints() {
    let (bytes, cmds) = sample();
    let decoded = decode(&bytes).unwrap();
    assert_eq!(decoded.len(), 5 + 8);
    assert_eq!(decoded, cmds);
}

// STROKE: op, pathId(1..5), thickness(5..9), cap 9, join 10, miter(11..15), paint 15.
fn stroke_bytes(cap: u8, join: u8, paint: u8) -> Vec<u8> {
    let mut b = vec![
        0x0B, 1, 0, 0, 0, 0, 0, 0, 0x40, cap, join, 0, 0, 0x80, 0x40, paint,
    ];
    b.extend([0, 0, 0, 0xff]);
    b
}

#[test]
fn decode_rejects_unknown_values() {
    let unknown = |offset, field, value| {
        Err(DecodeError::UnknownValue {
            offset,
            field,
            value,
        })
    };
    assert_eq!(decode(&stroke_bytes(3, 0, 0)), unknown(9, "cap", 3));
    assert_eq!(decode(&stroke_bytes(0, 3, 0)), unknown(10, "join", 3));
    assert_eq!(decode(&stroke_bytes(0, 0, 3)), unknown(15, "paint", 3));
    let rule = Err(DecodeError::UnknownFillRule { offset: 5, rule: 2 });
    assert_eq!(decode(&[0x09, 0, 0, 0, 0, 2]), rule);
    assert_eq!(decode(&[0x08, 0, 0, 0, 0, 2]), rule);
}

#[test]
fn unknown_value_display() {
    let e = DecodeError::UnknownValue {
        offset: 9,
        field: "cap",
        value: 3,
    };
    assert_eq!(e.to_string(), "unknown cap 3 at offset 9");
}

#[test]
fn decode_huge_stop_count_is_truncated() {
    let mut b = vec![0x09, 0, 0, 0, 0, 0];
    b.extend([0u8; 16]);
    b.extend([0xff; 4]);
    assert!(matches!(decode(&b), Err(DecodeError::Truncated { .. })));
}

#[test]
fn decode_rejects_unknown_blend_and_mime() {
    let unknown = |field, value| {
        Err(DecodeError::UnknownValue {
            offset: 5,
            field,
            value,
        })
    };
    assert_eq!(decode(&[0x0C, 0, 0, 0, 0, 12]), unknown("blend", 12));
    assert_eq!(
        decode(&[0x0E, 1, 0, 0, 0, 2, 0, 0, 0, 0]),
        Err(DecodeError::UnknownValue {
            offset: 5,
            field: "mime",
            value: 2
        })
    );
}

#[test]
fn decode_huge_image_length_is_truncated() {
    let b = [0x0E, 1, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
    assert!(matches!(decode(&b), Err(DecodeError::Truncated { .. })));
}

#[test]
fn roundtrip_layers_and_images() {
    let mut e = Encoder::new();
    e.layer_begin(0.5, BlendMode::Screen);
    e.define_image(3, ImageMime::Jpeg, &[1, 2, 3]);
    e.image(3, [0., 0., 4., 3.], 1.0);
    e.layer_end();
    assert_eq!(
        decode(e.as_bytes()).unwrap(),
        vec![
            Command::LayerBegin {
                opacity: 0.5,
                blend: BlendMode::Screen
            },
            Command::DefineImage {
                id: 3,
                mime: ImageMime::Jpeg,
                bytes: vec![1, 2, 3]
            },
            Command::Image {
                id: 3,
                rect: [0., 0., 4., 3.],
                opacity: 1.0
            },
            Command::LayerEnd,
        ]
    );
}

fn hex_bytes(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn shared_error_vectors() {
    let vectors = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/decode-errors.txt"
    ));
    for line in vectors
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let (hex, message) = line.split_once(' ').unwrap();
        assert_eq!(
            decode(&hex_bytes(hex)).unwrap_err().to_string(),
            message,
            "{hex}"
        );
    }
}

#[test]
fn decode_mask_opcodes_and_errors() {
    use crate::DrawMaskMode;

    let mut e = Encoder::new();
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
    assert_eq!(
        decode(e.as_bytes()).unwrap(),
        vec![
            Command::MaskBegin(DrawMaskMode::Alpha),
            Command::MaskContent,
            Command::MaskEnd,
            Command::MaskBegin(DrawMaskMode::Luminance),
            Command::MaskContent,
            Command::MaskEnd,
            Command::MaskBegin(DrawMaskMode::AlphaInverted),
            Command::MaskContent,
            Command::MaskEnd,
            Command::MaskBegin(DrawMaskMode::LuminanceInverted),
            Command::MaskContent,
            Command::MaskEnd,
        ]
    );
    let err = decode(&[0x10, 4]).unwrap_err();
    assert_eq!(
        err,
        DecodeError::UnknownValue {
            offset: 1,
            field: "mask",
            value: 4
        }
    );
    assert_eq!(err.to_string(), "unknown mask 4 at offset 1");
    assert_eq!(decode(&[0x10]), Err(DecodeError::Truncated { offset: 1 }));
}
