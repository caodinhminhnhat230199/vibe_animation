//! Draw-list colors and gradients to tiny-skia shaders (ADR-0004 gradient
//! rules). Gradient geometry is local: the fill or stroke transform (the CTM)
//! applies to the shader, so it lives in the current transform space.

use tiny_skia::{Color, GradientStop, LinearGradient, Point, RadialGradient, Shader, SpreadMode};
use vbie_draw::Paint;

pub(crate) fn color(argb: u32) -> Color {
    let [a, r, g, b] = argb.to_be_bytes();
    Color::from_rgba8(r, g, b, a)
}

/// `None` = skip the paint (fewer than 2 stops, radial radius not > 0).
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

/// Pad spread; tiny-skia interpolates unpremultiplied.
pub(crate) fn linear(
    start: [f32; 2],
    end: [f32; 2],
    stops: &[vbie_draw::GradientStop],
) -> Option<Shader<'static>> {
    LinearGradient::new(
        point(start),
        point(end),
        convert(stops)?,
        SpreadMode::Pad,
        tiny_skia::Transform::identity(),
    )
}

/// Inner radius 0, focal point = center, pad spread.
pub(crate) fn radial(
    center: [f32; 2],
    radius: f32,
    stops: &[vbie_draw::GradientStop],
) -> Option<Shader<'static>> {
    if radius.is_nan() || radius <= 0.0 {
        return None;
    }
    let c = point(center);
    RadialGradient::new(
        c,
        0.0,
        c,
        radius,
        convert(stops)?,
        SpreadMode::Pad,
        tiny_skia::Transform::identity(),
    )
}

fn point([x, y]: [f32; 2]) -> Point {
    Point::from_xy(x, y)
}

/// Positions clamped to [0, 1], NaN → 0; `None` for fewer than 2 stops.
fn convert(stops: &[vbie_draw::GradientStop]) -> Option<Vec<GradientStop>> {
    (stops.len() >= 2).then(|| {
        stops
            .iter()
            .map(|s| {
                let pos = if s.position.is_nan() {
                    0.0
                } else {
                    s.position.clamp(0.0, 1.0)
                };
                GradientStop::new(pos, color(s.argb))
            })
            .collect()
    })
}
