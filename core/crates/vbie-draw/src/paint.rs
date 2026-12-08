/// One gradient color stop (`argb` is 0xAARRGGBB).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    pub position: f32,
    pub argb: u32,
}

/// Stroke end cap; the discriminant is the wire value.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeCap {
    Butt = 0,
    Round = 1,
    Square = 2,
}

impl StrokeCap {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Butt),
            1 => Some(Self::Round),
            2 => Some(Self::Square),
            _ => None,
        }
    }
}

/// Stroke corner join; the discriminant is the wire value.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeJoin {
    Miter = 0,
    Round = 1,
    Bevel = 2,
}

impl StrokeJoin {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Miter),
            1 => Some(Self::Round),
            2 => Some(Self::Bevel),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokeStyle {
    pub thickness: f32,
    pub cap: StrokeCap,
    pub join: StrokeJoin,
    pub miter_limit: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Solid(u32),
    Linear {
        start: [f32; 2],
        end: [f32; 2],
        stops: Vec<GradientStop>,
    },
    Radial {
        center: [f32; 2],
        radius: f32,
        stops: Vec<GradientStop>,
    },
}

/// Layer blend mode (CSS names); the discriminant is the wire value.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendMode {
    Normal = 0,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion = 11,
}

impl BlendMode {
    const ALL: [BlendMode; 12] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Darken,
        Self::Lighten,
        Self::ColorDodge,
        Self::ColorBurn,
        Self::HardLight,
        Self::SoftLight,
        Self::Difference,
        Self::Exclusion,
    ];

    pub fn from_u8(v: u8) -> Option<Self> {
        Self::ALL.get(usize::from(v)).copied()
    }
}

/// Embedded image format; the discriminant is the wire value.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageMime {
    Png = 0,
    Jpeg = 1,
}

impl ImageMime {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Png),
            1 => Some(Self::Jpeg),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_from_u8() {
        assert_eq!(StrokeCap::from_u8(2), Some(StrokeCap::Square));
        assert_eq!(StrokeCap::from_u8(3), None);
        assert_eq!(StrokeJoin::from_u8(1), Some(StrokeJoin::Round));
        assert_eq!(StrokeJoin::from_u8(3), None);
        assert_eq!(BlendMode::from_u8(0), Some(BlendMode::Normal));
        assert_eq!(BlendMode::from_u8(11), Some(BlendMode::Exclusion));
        assert_eq!(BlendMode::from_u8(12), None);
        assert_eq!(ImageMime::from_u8(1), Some(ImageMime::Jpeg));
        assert_eq!(ImageMime::from_u8(2), None);
    }
}
