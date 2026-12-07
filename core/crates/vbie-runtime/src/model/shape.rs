use vbie_draw::{FillRule, Path};

pub(crate) struct FillDef {
    pub argb: u32,
    pub rule: FillRule,
}

pub(crate) struct ShapeDef {
    /// `[x, y, rotation, scale_x, scale_y]`, the base values an instance copies.
    pub base: [f32; 5],
    /// `(path id, geometry)`; ids are unique within the artboard, starting at 1.
    pub paths: Vec<(u32, Path)>,
    pub fills: Vec<FillDef>,
}
