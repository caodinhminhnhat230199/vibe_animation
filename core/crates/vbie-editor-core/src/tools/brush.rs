//! `brush_stroke`: hand-drawn lines. Each stroke's centerline becomes a filled outline whose width
//! follows pressure, tapers and seeded wobble, so it draws alike on every runtime. `boil` redraws the
//! strokes a few times and flips through them, like hand-drawn animation.

use serde::Deserialize;
use serde_json::Value as Json;
use std::fmt::Write;

use crate::{EditError, Editor};

use super::flipbook::{self, Flipbook, attribute, bad, check_color, check_name};
use super::motion_fx::noise;
use super::{ToolResult, args};

const MAX_STROKES: usize = 64;
const MAX_POINTS: usize = 128;
/// Curve segments of the whole call.
const MAX_SEGMENTS: usize = 24_000;
const MAX_COORDINATE: f32 = 100_000.0;
/// Samples along one stroke.
const SAMPLES: f32 = 24.0;

type P = [f32; 2];

#[derive(Deserialize, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Brush {
    #[default]
    Ink,
    Marker,
    Pencil,
    Dry,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Boil {
    #[serde(default = "boil_frames")]
    frames: usize,
    #[serde(default = "boil_fps")]
    fps: f32,
    #[serde(rename = "animationId")]
    animation_id: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stroke {
    name: Option<String>,
    /// [x, y] or [x, y, pressure 0..=1].
    points: Vec<Vec<f32>>,
    width: f32,
    color: String,
    #[serde(default)]
    closed: bool,
    /// Paints the inside of a closed stroke, slightly off the line.
    fill: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BrushArgs {
    name: String,
    strokes: Vec<Stroke>,
    #[serde(default)]
    brush: Brush,
    #[serde(default = "wobble")]
    wobble: f32,
    #[serde(default)]
    seed: u64,
    boil: Option<Boil>,
}

fn boil_frames() -> usize {
    3
}
fn boil_fps() -> f32 {
    8.0
}
fn wobble() -> f32 {
    0.4
}

/// A point of the centerline.
#[derive(Clone, Copy)]
struct Sample {
    at: P,
    normal: P,
    pressure: f32,
    /// Distance from the start.
    along: f32,
}

/// One pass of the brush over a centerline.
struct Pass {
    width: f32,
    /// Sideways offset.
    shift: f32,
    /// Part of the length that is painted.
    from: f32,
    to: f32,
    /// Part of the length over which each end narrows to a point.
    taper: P,
    opacity: f32,
}

fn curve(p: [f32; 4], t: f32) -> f32 {
    0.5 * (2.0 * p[1]
        + (p[2] - p[0]) * t
        + (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3]) * t * t
        + (3.0 * p[1] - p[0] - 3.0 * p[2] + p[3]) * t * t * t)
}

/// Smooth noise in -1..=1 along `x`, one independent track per number.
fn wave(seed: u64, track: u64, x: f32) -> f32 {
    let cell = x.max(0.0).floor();
    let t = x.max(0.0) - cell;
    let t = t * t * (3.0 - 2.0 * t);
    let at = |i: u64| noise(seed, 0, track, i);
    at(cell as u64) * (1.0 - t) + at(cell as u64 + 1) * t
}

/// Evenly spaced samples of a smooth curve through `points`.
fn centerline(points: &[[f32; 3]], closed: bool) -> Vec<Sample> {
    let n = points.len();
    let point = |i: isize| {
        if closed {
            points[i.rem_euclid(n as isize) as usize]
        } else {
            points[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let mut dense: Vec<([f32; 3], f32)> = Vec::new();
    let mut length = 0.0;
    let mut push = |p: [f32; 3]| {
        if let Some((last, _)) = dense.last() {
            length += (p[0] - last[0]).hypot(p[1] - last[1]);
        }
        dense.push((p, length));
    };
    for i in 0..(if closed { n } else { n - 1 }) as isize {
        let around = [point(i - 1), point(i), point(i + 1), point(i + 2)];
        for step in 0..16 {
            let t = step as f32 / 16.0;
            push(std::array::from_fn(|k| curve(around.map(|p| p[k]), t)));
        }
    }
    push(point(if closed { 0 } else { n as isize - 1 }));

    // A long stroke through many points needs more samples to keep its turns.
    let count = SAMPLES.max(3.0 * n as f32) as usize;
    let mut at = Vec::with_capacity(count + 1);
    let mut i = 0;
    for k in 0..=count {
        let along = length * k as f32 / count as f32;
        while i + 2 < dense.len() && dense[i + 1].1 < along {
            i += 1;
        }
        let ((a, from), (b, to)) = (dense[i], dense[i + 1]);
        let t = if to > from {
            ((along - from) / (to - from)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        at.push((
            std::array::from_fn::<f32, 3, _>(|c| a[c] + (b[c] - a[c]) * t),
            along,
        ));
    }
    (0..=count)
        .map(|k| {
            let (before, after) = if closed {
                (at[(k + count - 1) % count].0, at[(k + 1) % count].0)
            } else {
                (at[k.saturating_sub(1)].0, at[(k + 1).min(count)].0)
            };
            let [tx, ty] = [after[0] - before[0], after[1] - before[1]];
            let size = tx.hypot(ty).max(f32::EPSILON);
            let ([x, y, pressure], along) = at[k];
            Sample {
                at: [x, y],
                normal: [-ty / size, tx / size],
                pressure: pressure.clamp(0.0, 1.0),
                along,
            }
        })
        .collect()
}

/// A closed smooth path through `ring`.
fn smooth(ring: &[P], out: &mut String, segments: &mut usize) -> Result<(), EditError> {
    *segments += ring.len();
    if *segments > MAX_SEGMENTS {
        return Err(bad(
            "too many strokes; split them over several calls or boil fewer frames",
        ));
    }
    let n = ring.len();
    let _ = write!(out, "M{:.2} {:.2}", ring[0][0], ring[0][1]);
    for i in 0..n {
        let [a, b, c, d] = [(i + n - 1) % n, i, (i + 1) % n, (i + 2) % n].map(|k| ring[k]);
        let _ = write!(
            out,
            "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
            b[0] + (c[0] - a[0]) / 6.0,
            b[1] + (c[1] - a[1]) / 6.0,
            c[0] - (d[0] - b[0]) / 6.0,
            c[1] - (d[1] - b[1]) / 6.0,
            c[0],
            c[1]
        );
    }
    out.push('Z');
    Ok(())
}

/// The outline of one pass: down the left side, around the end, back up the right side.
fn ribbon(line: &[Sample], pass: &Pass, wobble: f32, seed: u64) -> Vec<P> {
    let length = line.last().map_or(0.0, |s| s.along);
    let period = (pass.width * 5.0).max(length / 12.0);
    let part: Vec<_> = line
        .iter()
        .filter(|s| (pass.from..=pass.to).contains(&(s.along / length)))
        .collect();
    let sides: Vec<(P, P, f32, P)> = part
        .iter()
        .map(|s| {
            let t = ((s.along / length - pass.from) / (pass.to - pass.from)).clamp(0.0, 1.0);
            let end = |left: f32, taper: f32| {
                if taper > 0.0 {
                    (left / taper).min(1.0).sqrt()
                } else {
                    1.0
                }
            };
            let narrow = end(t, pass.taper[0]) * end(1.0 - t, pass.taper[1]);
            let uneven = 1.0 + 0.35 * wobble * wave(seed, 1, s.along / period);
            let half = (pass.width / 2.0 * s.pressure * narrow * uneven).max(pass.width * 0.02);
            let drift =
                pass.shift + 0.4 * wobble * pass.width * wave(seed, 2, s.along / period / 2.0);
            let offset = |d: f32| [s.at[0] + s.normal[0] * d, s.at[1] + s.normal[1] * d];
            (offset(drift + half), offset(drift - half), half, s.normal)
        })
        .collect();
    let cap = |(left, right, half, normal): &(P, P, f32, P), way: f32| {
        [
            f32::midpoint(left[0], right[0]) + normal[1] * half * way,
            f32::midpoint(left[1], right[1]) - normal[0] * half * way,
        ]
    };
    let mut ring: Vec<P> = sides.iter().map(|s| s.0).collect();
    ring.extend(sides.last().map(|s| cap(s, 1.0)));
    ring.extend(sides.iter().rev().map(|s| s.1));
    ring.extend(sides.first().map(|s| cap(s, -1.0)));
    ring
}

fn passes(brush: Brush, width: f32, closed: bool, seed: u64) -> Vec<Pass> {
    let one = |width, shift, taper, opacity| Pass {
        width,
        shift,
        from: 0.0,
        to: 1.0,
        taper,
        opacity,
    };
    // A closed line meets itself, so its ends stay full.
    let taper = |ends: P| if closed { [0.0, 0.0] } else { ends };
    match brush {
        Brush::Ink => vec![one(width, 0.0, taper([0.3, 0.4]), 1.0)],
        Brush::Marker => vec![one(width, 0.0, [0.0, 0.0], 1.0)],
        Brush::Pencil => vec![
            one(width * 0.7, width * -0.1, taper([0.08, 0.12]), 0.75),
            one(width * 0.5, width * 0.12, taper([0.12, 0.08]), 0.6),
        ],
        Brush::Dry => (0..5u64)
            .map(|i| {
                let ragged = |track| (noise(seed, i as u32, track, 0) + 1.0) * 0.07;
                Pass {
                    width: width * (0.17 + 0.05 * noise(seed, i as u32, 5, 0)),
                    shift: width * (i as f32 - 2.0) * 0.2,
                    from: ragged(3),
                    to: 1.0 - ragged(4),
                    taper: [0.04, 0.1],
                    opacity: 0.92,
                }
            })
            .collect(),
    }
}

fn check(stroke: &Stroke, index: usize) -> Result<Vec<[f32; 3]>, EditError> {
    let fail = |what: &str| Err(bad(format!("stroke {}: {what}", index + 1)));
    if !(2..=MAX_POINTS).contains(&stroke.points.len())
        || (stroke.closed && stroke.points.len() < 3)
    {
        return fail("needs 2 to 128 points, at least 3 when closed");
    }
    if !(0.1..=1000.0).contains(&stroke.width) {
        return fail("width must be 0.1 to 1000");
    }
    if let Some(name) = &stroke.name {
        check_name(name)?;
    }
    check_color(&stroke.color)?;
    if let Some(fill) = &stroke.fill {
        check_color(fill)?;
        if !stroke.closed {
            return fail("fill needs closed: true");
        }
    }
    let mut points = Vec::with_capacity(stroke.points.len());
    for point in &stroke.points {
        let (x, y, pressure) = match point[..] {
            [x, y] => (x, y, 1.0),
            [x, y, pressure] => (x, y, pressure),
            _ => return fail("points are [x, y] or [x, y, pressure]"),
        };
        if x.abs() > MAX_COORDINATE || y.abs() > MAX_COORDINATE || !x.is_finite() || !y.is_finite()
        {
            return fail("coordinates must stay within 100000");
        }
        if !(0.0..=1.0).contains(&pressure) {
            return fail("pressure must be 0 to 1");
        }
        points.push([x, y, pressure]);
    }
    let length: f32 = points
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum();
    if length < 0.01 {
        return fail("has no length");
    }
    Ok(points)
}

fn markup(
    stroke: &Stroke,
    line: &[Sample],
    input: &BrushArgs,
    seed: u64,
    segments: &mut usize,
) -> Result<String, EditError> {
    let mut out = String::from("<g");
    if let Some(name) = &stroke.name {
        let _ = write!(out, r#" id="{}""#, attribute(name));
    }
    out.push('>');
    if let Some(fill) = &stroke.fill {
        // Color laid down by hand misses the line a little.
        let off = |track| noise(seed, 9, track, 0) * input.wobble * stroke.width * 0.6;
        let (dx, dy) = (off(0), off(1));
        let ring: Vec<P> = line[1..]
            .iter()
            .map(|s| [s.at[0] + dx, s.at[1] + dy])
            .collect();
        let mut path = String::new();
        smooth(&ring, &mut path, segments)?;
        let _ = write!(out, r#"<path fill="{fill}" d="{path}"/>"#);
    }
    for (i, pass) in passes(input.brush, stroke.width, stroke.closed, seed)
        .iter()
        .enumerate()
    {
        let ring = ribbon(line, pass, input.wobble, seed.wrapping_add(i as u64 * 101));
        let mut path = String::new();
        smooth(&ring, &mut path, segments)?;
        let _ = write!(
            out,
            r#"<path fill="{}" fill-opacity="{}" d="{path}"/>"#,
            stroke.color, pass.opacity
        );
    }
    out.push_str("</g>");
    Ok(out)
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: BrushArgs = args(value)?;
    check_name(&input.name)?;
    if !(1..=MAX_STROKES).contains(&input.strokes.len()) {
        return Err(bad("pass 1 to 64 strokes"));
    }
    if !(0.0..=1.0).contains(&input.wobble) {
        return Err(bad("wobble must be 0 to 1"));
    }
    let (frames, book) = match &input.boil {
        Some(boil) if !(2..=6).contains(&boil.frames) || !(1.0..=24.0).contains(&boil.fps) => {
            return Err(bad("boil takes 2 to 6 frames at 1 to 24 fps"));
        }
        Some(boil) => (
            boil.frames,
            Flipbook {
                animation_id: boil.animation_id,
                fps: boil.fps,
            },
        ),
        None => (
            1,
            Flipbook {
                animation_id: None,
                fps: 1.0,
            },
        ),
    };
    let lines = input
        .strokes
        .iter()
        .enumerate()
        .map(|(i, stroke)| check(stroke, i).map(|points| centerline(&points, stroke.closed)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut segments = 0;
    let mut art = Vec::with_capacity(frames);
    for frame in 0..frames as u64 {
        let mut drawing = String::new();
        for (i, (stroke, line)) in input.strokes.iter().zip(&lines).enumerate() {
            let seed = input
                .seed
                .wrapping_mul(1_000_003)
                .wrapping_add(frame * 8191 + i as u64 * 31);
            drawing.push_str(&markup(stroke, line, &input, seed, &mut segments)?);
        }
        art.push(drawing);
    }
    flipbook::place(editor, &input.name, [0.0, 0.0], &art, &book)
        .map(|out| ToolResult::Json(Json::Object(out)))
}
