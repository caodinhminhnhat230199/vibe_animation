use crate::{
    BlendMode, Command, DrawEffect, DrawEffectKind, DrawMaskMode, FillRule, GradientStop,
    ImageMime, Paint, Path, StrokeCap, StrokeJoin, Verb,
};
use std::fmt::Write;

/// `2^53 − 1`: the largest integer every runtime (f64 in TS) holds exactly.
const MAX_EXACT: f64 = 9_007_199_254_740_991.0;

/// Format a float with 3 decimals. Rule (shared with the TS and Dart runtimes):
/// `n = round_half_away_from_zero(f64(v) * 1000)` clamped to `±(2^53 − 1)`
/// (NaN → 0); `n == 0` prints `0.000` (never `-0.000`).
fn num(v: f32) -> String {
    // f64::round = half away from zero; `NaN as i64` is 0.
    let n = (f64::from(v) * 1000.0).round().clamp(-MAX_EXACT, MAX_EXACT) as i64;
    if n == 0 {
        return "0.000".to_string();
    }
    let a = n.unsigned_abs();
    format!(
        "{}{}.{:03}",
        if n < 0 { "-" } else { "" },
        a / 1000,
        a % 1000
    )
}

fn rule_name(rule: FillRule) -> &'static str {
    match rule {
        FillRule::NonZero => "nonzero",
        FillRule::EvenOdd => "evenodd",
    }
}

fn blend_name(blend: BlendMode) -> &'static str {
    match blend {
        BlendMode::Normal => "normal",
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::HardLight => "hard-light",
        BlendMode::SoftLight => "soft-light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
    }
}

/// Verbs and points, shared by DEFINE_PATH and UPDATE_PATH.
fn write_path(out: &mut String, path: &Path) {
    let mut pts = path.points.iter();
    for verb in &path.verbs {
        let n = match verb {
            Verb::Move => {
                out.push_str(" M");
                1
            }
            Verb::Line => {
                out.push_str(" L");
                1
            }
            Verb::Cubic => {
                out.push_str(" C");
                3
            }
            Verb::Close => {
                out.push_str(" Z");
                0
            }
        };
        for [x, y] in pts.by_ref().take(n) {
            let _ = write!(out, " {} {}", num(*x), num(*y));
        }
    }
}

fn write_stops(out: &mut String, stops: &[GradientStop]) {
    for s in stops {
        let _ = write!(out, " {} 0x{:08x}", num(s.position), s.argb);
    }
}

fn write_linear(out: &mut String, start: [f32; 2], end: [f32; 2], stops: &[GradientStop]) {
    let _ = write!(
        out,
        "{} {} {} {}",
        num(start[0]),
        num(start[1]),
        num(end[0]),
        num(end[1])
    );
    write_stops(out, stops);
}

fn write_radial(out: &mut String, center: [f32; 2], radius: f32, stops: &[GradientStop]) {
    let _ = write!(out, "{} {} {}", num(center[0]), num(center[1]), num(radius));
    write_stops(out, stops);
}

fn write_paint(out: &mut String, paint: &Paint) {
    match paint {
        Paint::Solid(argb) => {
            let _ = write!(out, "solid 0x{argb:08x}");
        }
        Paint::Linear { start, end, stops } => {
            out.push_str("linear ");
            write_linear(out, *start, *end, stops);
        }
        Paint::Radial {
            center,
            radius,
            stops,
        } => {
            out.push_str("radial ");
            write_radial(out, *center, *radius, stops);
        }
    }
}

/// Text form of a command list; the golden-test format shared by every runtime.
pub fn debug_dump(commands: &[Command]) -> String {
    let mut out = String::new();
    // Writing to a String cannot fail, so the results are ignored.
    for cmd in commands {
        match cmd {
            Command::DefinePath { id, path } => {
                let _ = write!(out, "DEFINE_PATH {id}");
                write_path(&mut out, path);
            }
            Command::UpdatePath { id, path } => {
                let _ = write!(out, "UPDATE_PATH {id}");
                write_path(&mut out, path);
            }
            Command::FreePath { id } => {
                let _ = write!(out, "FREE_PATH {id}");
            }
            Command::ClipPath {
                path_id,
                rule,
                matrix,
            } => {
                let _ = write!(out, "CLIP_PATH {path_id} {}", rule_name(*rule));
                for v in matrix.0 {
                    let _ = write!(out, " {}", num(v));
                }
            }
            Command::FillLinear {
                path_id,
                rule,
                start,
                end,
                stops,
            } => {
                let _ = write!(out, "FILL_LINEAR {path_id} {} ", rule_name(*rule));
                write_linear(&mut out, *start, *end, stops);
            }
            Command::FillRadial {
                path_id,
                rule,
                center,
                radius,
                stops,
            } => {
                let _ = write!(out, "FILL_RADIAL {path_id} {} ", rule_name(*rule));
                write_radial(&mut out, *center, *radius, stops);
            }
            Command::Stroke {
                path_id,
                style,
                paint,
            } => {
                let cap = match style.cap {
                    StrokeCap::Butt => "butt",
                    StrokeCap::Round => "round",
                    StrokeCap::Square => "square",
                };
                let join = match style.join {
                    StrokeJoin::Miter => "miter",
                    StrokeJoin::Round => "round",
                    StrokeJoin::Bevel => "bevel",
                };
                let _ = write!(
                    out,
                    "STROKE {path_id} {} {cap} {join} {} ",
                    num(style.thickness),
                    num(style.miter_limit)
                );
                write_paint(&mut out, paint);
            }
            Command::LayerBegin { opacity, blend } => {
                let _ = write!(out, "LAYER_BEGIN {} {}", num(*opacity), blend_name(*blend));
            }
            Command::EffectBegin {
                opacity,
                blend,
                effect,
                sigma,
                tint,
            } => {
                let effect = match effect {
                    DrawEffect::Blur => "blur",
                    DrawEffect::Glow => "glow",
                };
                let _ = write!(
                    out,
                    "EFFECT_BEGIN {} {} {effect} {} #{tint:08X}",
                    num(*opacity),
                    blend_name(*blend),
                    num(*sigma)
                );
            }
            Command::EffectStackBegin {
                opacity,
                blend,
                effects,
            } => {
                let _ = write!(
                    out,
                    "EFFECT_STACK_BEGIN {} {} {}",
                    num(*opacity),
                    blend_name(*blend),
                    effects.len()
                );
                for e in effects {
                    let kind = match e.kind {
                        DrawEffectKind::LayerBlur => "layerBlur",
                        DrawEffectKind::OuterGlow => "outerGlow",
                        DrawEffectKind::DropShadow => "dropShadow",
                        DrawEffectKind::InnerShadow => "innerShadow",
                        DrawEffectKind::BackgroundBlur => "backgroundBlur",
                    };
                    let _ = write!(
                        out,
                        " ({kind} {} {} {} {} #{:08X})",
                        num(e.sigma),
                        num(e.offset_x),
                        num(e.offset_y),
                        num(e.spread),
                        e.color
                    );
                }
            }
            Command::LayerEnd => out.push_str("LAYER_END"),
            Command::DefineImage { id, mime, bytes } => {
                let mime = match mime {
                    ImageMime::Png => "png",
                    ImageMime::Jpeg => "jpeg",
                };
                let _ = write!(out, "DEFINE_IMAGE {id} {mime} {}", bytes.len());
            }
            Command::Image { id, rect, opacity } => {
                let _ = write!(out, "IMAGE {id}");
                for v in rect {
                    let _ = write!(out, " {}", num(*v));
                }
                let _ = write!(out, " {}", num(*opacity));
            }
            Command::MaskBegin(mode) => {
                let name = match mode {
                    DrawMaskMode::Alpha => "alpha",
                    DrawMaskMode::Luminance => "luminance",
                    DrawMaskMode::AlphaInverted => "alpha-inverted",
                    DrawMaskMode::LuminanceInverted => "luminance-inverted",
                };
                let _ = write!(out, "MASK_BEGIN {name}");
            }
            Command::MaskContent => out.push_str("MASK_CONTENT"),
            Command::MaskEnd => out.push_str("MASK_END"),
            Command::Vertices {
                image_id,
                vertices,
                indices,
                paint,
            } => {
                let _ = write!(out, "VERTICES {image_id} {}", vertices.len());
                for v in vertices {
                    let _ = write!(out, " {} {} {} {}", num(v.x), num(v.y), num(v.u), num(v.v));
                }
                let _ = write!(out, " {}", indices.len());
                for idx in indices {
                    let _ = write!(out, " {idx}");
                }
                out.push(' ');
                write_paint(&mut out, paint);
            }
            Command::Save => out.push_str("SAVE"),
            Command::Restore => out.push_str("RESTORE"),
            Command::Transform(m) => {
                out.push_str("TRANSFORM");
                for v in m.0 {
                    let _ = write!(out, " {}", num(v));
                }
            }
            Command::FillSolid {
                path_id,
                argb,
                rule,
            } => {
                let _ = write!(
                    out,
                    "FILL_SOLID {path_id} 0x{argb:08x} {}",
                    rule_name(*rule)
                );
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GradientStop, Mat2D, Paint, Path, StrokeCap, StrokeJoin, StrokeStyle};

    #[test]
    fn debug_dump_sample() {
        let cmds = vec![
            Command::DefinePath {
                id: 1,
                path: Path::rect(100.0, 50.0),
            },
            Command::Save,
            Command::Transform(Mat2D([1.0, -0.0, 0.0, 1.0, 100.0, 40.0])),
            Command::FillSolid {
                path_id: 1,
                argb: 0xff3b5bdb,
                rule: FillRule::NonZero,
            },
            Command::Restore,
        ];
        let expected = "\
DEFINE_PATH 1 M -50.000 -25.000 L 50.000 -25.000 L 50.000 25.000 L -50.000 25.000 Z
SAVE
TRANSFORM 1.000 0.000 0.000 1.000 100.000 40.000
FILL_SOLID 1 0xff3b5bdb nonzero
RESTORE
";
        assert_eq!(debug_dump(&cmds), expected);
    }

    #[test]
    fn debug_dump_cubic_and_evenodd() {
        let path = Path {
            verbs: vec![Verb::Move, Verb::Cubic],
            points: vec![[0.0, 0.0], [1.0, 2.0], [3.0, 4.0], [5.0, 6.0]],
        };
        let cmds = vec![
            Command::DefinePath { id: 2, path },
            Command::FillSolid {
                path_id: 2,
                argb: 0x00000001,
                rule: FillRule::EvenOdd,
            },
        ];
        assert_eq!(
            debug_dump(&cmds),
            "DEFINE_PATH 2 M 0.000 0.000 C 1.000 2.000 3.000 4.000 5.000 6.000\nFILL_SOLID 2 0x00000001 evenodd\n"
        );
    }

    #[test]
    fn tiny_values_print_zero() {
        assert_eq!(num(-0.0004), "0.000");
        assert_eq!(num(-0.001), "-0.001");
    }

    #[test]
    fn num_matches_shared_vectors() {
        let vectors = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../fixtures/debug-num-vectors.txt"
        ));
        for line in vectors
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let (hex, want) = line.split_once(' ').unwrap();
            let v = f32::from_bits(u32::from_str_radix(hex, 16).unwrap());
            assert_eq!(num(v), want, "{hex}");
        }
    }

    #[test]
    fn debug_v1_paint_lines() {
        let stops = vec![
            GradientStop {
                position: 0.0,
                argb: 0xffff0000,
            },
            GradientStop {
                position: 1.0,
                argb: 0x800000ff,
            },
        ];
        let radial_stops = vec![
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
        let st = |thickness, cap, join, miter_limit| StrokeStyle {
            thickness,
            cap,
            join,
            miter_limit,
        };
        let cmds = vec![
            Command::UpdatePath {
                id: 2,
                path: Path {
                    verbs: vec![Verb::Move],
                    points: vec![[1.0, 2.0]],
                },
            },
            Command::FreePath { id: 9 },
            Command::ClipPath {
                path_id: 3,
                rule: FillRule::EvenOdd,
                matrix: Mat2D::IDENTITY,
            },
            Command::FillLinear {
                path_id: 1,
                rule: FillRule::NonZero,
                start: [0., 0.],
                end: [10., 0.],
                stops: stops.clone(),
            },
            Command::FillRadial {
                path_id: 1,
                rule: FillRule::EvenOdd,
                center: [5., 5.],
                radius: 5.,
                stops: radial_stops.clone(),
            },
            Command::Stroke {
                path_id: 1,
                style: st(2., StrokeCap::Round, StrokeJoin::Bevel, 4.),
                paint: Paint::Solid(0xff000000),
            },
            Command::Stroke {
                path_id: 1,
                style: st(1.5, StrokeCap::Butt, StrokeJoin::Miter, 4.),
                paint: Paint::Linear {
                    start: [0., 0.],
                    end: [10., 0.],
                    stops,
                },
            },
            Command::Stroke {
                path_id: 1,
                style: st(3., StrokeCap::Square, StrokeJoin::Round, 10.),
                paint: Paint::Radial {
                    center: [5., 5.],
                    radius: 5.,
                    stops: vec![
                        GradientStop {
                            position: 0.0,
                            argb: 0xffffffff,
                        },
                        GradientStop {
                            position: 1.0,
                            argb: 0x00000000,
                        },
                    ],
                },
            },
        ];
        let expected = "\
UPDATE_PATH 2 M 1.000 2.000
FREE_PATH 9
CLIP_PATH 3 evenodd 1.000 0.000 0.000 1.000 0.000 0.000
FILL_LINEAR 1 nonzero 0.000 0.000 10.000 0.000 0.000 0xffff0000 1.000 0x800000ff
FILL_RADIAL 1 evenodd 5.000 5.000 5.000 0.000 0xffffffff 0.500 0xff00ff00 1.000 0x00000000
STROKE 1 2.000 round bevel 4.000 solid 0xff000000
STROKE 1 1.500 butt miter 4.000 linear 0.000 0.000 10.000 0.000 0.000 0xffff0000 1.000 0x800000ff
STROKE 1 3.000 square round 10.000 radial 5.000 5.000 5.000 0.000 0xffffffff 1.000 0x00000000
";
        assert_eq!(debug_dump(&cmds), expected);
    }

    #[test]
    fn debug_dump_short_points() {
        let bytes = [
            0x01, 1, 0, 0, 0, 2, 0, 0, 0, 0x00, 0x02, 2, 0, 0, 0, 0, 0, 0x80, 0x3f, 0, 0, 0, 0x40,
            0, 0, 0x40, 0x40, 0, 0, 0x80, 0x40,
        ];
        let cmds = crate::decode(&bytes).unwrap();
        assert_eq!(
            debug_dump(&cmds),
            "DEFINE_PATH 1 M 1.000 2.000 C 3.000 4.000\n"
        );
    }

    #[test]
    fn debug_layer_and_image_lines() {
        let cmds = vec![
            Command::LayerBegin {
                opacity: 0.5,
                blend: BlendMode::Multiply,
            },
            Command::LayerBegin {
                opacity: 1.0,
                blend: BlendMode::ColorDodge,
            },
            Command::LayerEnd,
            Command::DefineImage {
                id: 1,
                mime: ImageMime::Png,
                bytes: vec![1, 2],
            },
            Command::DefineImage {
                id: 2,
                mime: ImageMime::Jpeg,
                bytes: vec![1, 2, 3],
            },
            Command::Image {
                id: 1,
                rect: [-5., -5., 10., 10.],
                opacity: 0.75,
            },
        ];
        assert_eq!(
            debug_dump(&cmds),
            "LAYER_BEGIN 0.500 multiply\nLAYER_BEGIN 1.000 color-dodge\nLAYER_END\nDEFINE_IMAGE 1 png 2\nDEFINE_IMAGE 2 jpeg 3\nIMAGE 1 -5.000 -5.000 10.000 10.000 0.750\n"
        );
    }
}
