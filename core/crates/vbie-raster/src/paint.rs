//! Draw-list colors and gradients to tiny-skia shaders (ADR-0004 gradient
//! rules). Gradient geometry is local: the fill or stroke transform (the CTM)
//! applies to the shader, so it lives in the current transform space.

use std::cmp::Ordering;
use tiny_skia::{
    Color, GradientStop, LinearGradient, Point, RadialGradient, Shader, SpreadMode, Transform,
};
use vbie_draw::Paint;

pub(crate) fn color(argb: u32) -> Color {
    let [a, r, g, b] = argb.to_be_bytes();
    Color::from_rgba8(r, g, b, a)
}

/// `None` = skip the paint (fewer than 2 stops, radial radius not > 0,
/// non-finite geometry).
pub(crate) fn shader(paint: &Paint) -> Option<Shader<'static>> {
    match paint {
        Paint::Solid(argb) => Some(Shader::SolidColor(color(*argb))),
        Paint::Linear { start, end, stops } => linear(*start, *end, stops),
        Paint::Radial {
            center,
            radius,
            stops,
        } => radial(*center, *radius, stops),
    }
}

/// Pad spread; tiny-skia interpolates unpremultiplied. `start == end` is a
/// solid of the last stop.
pub(crate) fn linear(
    start: [f32; 2],
    end: [f32; 2],
    stops: &[vbie_draw::GradientStop],
) -> Option<Shader<'static>> {
    let stops = sorted(stops)?;
    if !finite(&[start[0], start[1], end[0], end[1]]) {
        return None;
    }
    if start == end {
        return last(&stops);
    }
    LinearGradient::new(
        point(start),
        point(end),
        tiny_stops(stops),
        SpreadMode::Pad,
        Transform::identity(),
    )
}

/// Below this radius tiny-skia sees the radii as equal and returns `None`.
const MIN_RADIUS: f32 = 1.0 / 32768.0;

/// Inner radius 0, focal point = center, pad spread. A radius not > 0 is
/// skipped; one ≤ `MIN_RADIUS` is a solid of the last stop.
pub(crate) fn radial(
    center: [f32; 2],
    radius: f32,
    stops: &[vbie_draw::GradientStop],
) -> Option<Shader<'static>> {
    let stops = sorted(stops)?;
    if !finite(&[center[0], center[1], radius]) || radius <= 0.0 {
        return None;
    }
    if radius <= MIN_RADIUS {
        return last(&stops);
    }
    let c = point(center);
    let stops = tiny_stops(stops);
    RadialGradient::new(
        c,
        0.0,
        c,
        radius,
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    )
}

/// Non-finite gradient geometry skips the paint (ADR-0004).
fn finite(v: &[f32]) -> bool {
    v.iter().all(|v| v.is_finite())
}

fn point([x, y]: [f32; 2]) -> Point {
    Point::from_xy(x, y)
}

/// Positions clamped to [0, 1] (NaN → 0), then stable-sorted by position;
/// `None` for fewer than 2 stops.
fn sorted(stops: &[vbie_draw::GradientStop]) -> Option<Vec<(f32, u32)>> {
    if stops.len() < 2 {
        return None;
    }
    let mut v: Vec<(f32, u32)> = stops.iter().map(|s| (unit(s.position), s.argb)).collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    Some(v)
}

/// Clamped to [0, 1], NaN → 0 (stop positions and opacities).
pub(crate) fn unit(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

fn tiny_stops(stops: Vec<(f32, u32)>) -> Vec<GradientStop> {
    stops
        .into_iter()
        .map(|(p, argb)| GradientStop::new(p, color(argb)))
        .collect()
}

fn last(stops: &[(f32, u32)]) -> Option<Shader<'static>> {
    stops
        .last()
        .map(|(_, argb)| Shader::SolidColor(color(*argb)))
}
