use vbie_draw::FillRule;

pub(crate) struct PaintDef {
    pub kind: PaintKind,
    pub source: PaintSource,
}

pub(crate) enum PaintKind {
    Fill(FillRule),
}

pub(crate) enum PaintSource {
    /// No paint child: transparent, as in P0.
    None,
    /// Color slot.
    Solid(usize),
}
