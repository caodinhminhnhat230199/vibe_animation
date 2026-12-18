//! Builds `LayoutContainerDef` and `LayoutSizingDef` from validated objects (format 1.8).

use vbie_format::{Object, Value};
use vbie_schema::{
    LayoutAlign, LayoutAlignSelf, LayoutDirection, LayoutJustify, LayoutSizingMode, props, types,
};

use super::scene::SceneBuilder;
use super::slots::Slots;
use crate::model::layout::{LayoutContainerDef, LayoutSizingDef};

pub(crate) fn container_under<'a>(
    o: &Object,
    children: impl Iterator<Item = &'a Object>,
    slots: &mut Slots,
) -> Option<LayoutContainerDef> {
    let c = children
        .into_iter()
        .find(|k| k.type_key == types::LAYOUT_CONTAINER)?;
    Some(LayoutContainerDef {
        direction: LayoutDirection::from_u32(c.uint(props::DIRECTION))
            .unwrap_or(LayoutDirection::Row),
        gap: slots.float(c, props::GAP),
        pad_top: slots.float(c, props::PAD_TOP),
        pad_right: slots.float(c, props::PAD_RIGHT),
        pad_bottom: slots.float(c, props::PAD_BOTTOM),
        pad_left: slots.float(c, props::PAD_LEFT),
        align_items: LayoutAlign::from_u32(c.uint(props::ALIGN_ITEMS))
            .unwrap_or(LayoutAlign::Start),
        justify_content: LayoutJustify::from_u32(c.uint(props::JUSTIFY_CONTENT))
            .unwrap_or(LayoutJustify::Start),
        wrap: matches!(c.get(props::LAYOUT_WRAP), Some(Value::Bool(true)))
            || matches!(o.get(props::LAYOUT_WRAP), Some(Value::Bool(true))),
    })
}

pub(crate) fn sizing_under<'a>(
    children: impl Iterator<Item = &'a Object>,
    slots: &mut Slots,
) -> Option<LayoutSizingDef> {
    let s = children
        .into_iter()
        .find(|k| k.type_key == types::LAYOUT_SIZING)?;
    Some(LayoutSizingDef {
        width_mode: LayoutSizingMode::from_u32(s.uint(props::WIDTH_MODE))
            .unwrap_or(LayoutSizingMode::Fixed),
        height_mode: LayoutSizingMode::from_u32(s.uint(props::HEIGHT_MODE))
            .unwrap_or(LayoutSizingMode::Fixed),
        min_width: slots.float(s, props::MIN_WIDTH),
        max_width: slots.float(s, props::MAX_WIDTH),
        min_height: slots.float(s, props::MIN_HEIGHT),
        max_height: slots.float(s, props::MAX_HEIGHT),
        flex_grow: slots.float(s, props::FLEX_GROW),
        align_self: LayoutAlignSelf::from_u32(s.uint(props::ALIGN_SELF))
            .unwrap_or(LayoutAlignSelf::Auto),
    })
}

impl SceneBuilder<'_> {
    pub(super) fn build_node_layout(
        &mut self,
        o: &Object,
    ) -> (Option<LayoutContainerDef>, Option<LayoutSizingDef>) {
        let kids: Vec<&Object> = self.children_of(o).collect();
        let lc = container_under(o, kids.iter().copied(), &mut self.slots);
        let ls = sizing_under(kids.iter().copied(), &mut self.slots);
        if lc.is_some() || ls.is_some() {
            self.has_layout = true;
        }
        (lc, ls)
    }
}
