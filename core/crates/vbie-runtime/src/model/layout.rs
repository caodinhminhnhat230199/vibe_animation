//! Immutable Flexbox container & child sizing slots (format 1.8).

use vbie_schema::{LayoutAlign, LayoutAlignSelf, LayoutDirection, LayoutJustify, LayoutSizingMode};

#[derive(Clone, Debug)]
pub(crate) struct LayoutContainerDef {
    pub direction: LayoutDirection,
    pub gap: usize,
    pub pad_top: usize,
    pub pad_right: usize,
    pub pad_bottom: usize,
    pub pad_left: usize,
    pub align_items: LayoutAlign,
    pub justify_content: LayoutJustify,
    pub wrap: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct LayoutSizingDef {
    pub width_mode: LayoutSizingMode,
    pub height_mode: LayoutSizingMode,
    pub min_width: usize,
    pub max_width: usize,
    pub min_height: usize,
    pub max_height: usize,
    pub flex_grow: usize,
    pub align_self: LayoutAlignSelf,
}
