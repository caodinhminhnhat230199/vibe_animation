//! Straight-sRGB ARGB color interpolation.

/// Per-channel `clamp(round_half_away(a + (b - a) * p), 0, 255)` on A, R, G, B.
pub fn lerp_color(a: u32, b: u32, p: f32) -> u32 {
    let p = f64::from(p);
    (0..4).fold(0u32, |acc, i| {
        let sh = i * 8;
        let (x, y) = (f64::from((a >> sh) & 255), f64::from((b >> sh) & 255));
        let v = (x + (y - x) * p).round().clamp(0.0, 255.0) as u32;
        acc | (v << sh)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_color_values() {
        assert_eq!(lerp_color(0xff00_0000, 0xffff_ffff, 0.5), 0xff80_8080);
        assert_eq!(lerp_color(0x00ff_0000, 0xffff_0000, 0.25), 0x40ff_0000);
        assert_eq!(lerp_color(0xff00_0000, 0xff00_00ff, 1.5), 0xff00_00ff);
        assert_eq!(lerp_color(0xff00_0000, 0xff00_00ff, -0.5), 0xff00_0000);
    }
}
