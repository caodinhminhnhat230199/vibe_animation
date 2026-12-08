use vbie_draw::{FillRule, StrokeCap, StrokeJoin};

pub(crate) struct PaintDef {
    pub kind: PaintKind,
    pub source: PaintSource,
}

pub(crate) enum PaintKind {
    Fill(FillRule),
    /// Float slots; `path` indexes `ArtboardDef::paths`.
    Stroke {
        path: usize,
        thickness: usize,
        miter_limit: usize,
        cap: StrokeCap,
        join: StrokeJoin,
    },
}

/// Color and position slots of one GradientStop.
pub(crate) struct StopDef {
    pub color: usize,
    pub position: usize,
}

pub(crate) enum PaintSource {
    /// No paint child: transparent, as in P0.
    None,
    /// Color slot.
    Solid(usize),
    Linear {
        start: [usize; 2],
        end: [usize; 2],
        stops: Vec<StopDef>,
    },
    Radial {
        center: [usize; 2],
        radius: usize,
        stops: Vec<StopDef>,
    },
}
