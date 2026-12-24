//! Builds ViewModel definitions, per-instance overrides, bindings, and
//! ComponentInstance descriptors from validated document objects (format 1.8).

use std::collections::{HashMap, HashSet};

use vbie_format::{Object, Value};
use vbie_schema::{BindingDir, ViewModelKind, props, types};

use super::scene::SceneBuilder;
use super::slots::Slots;
use crate::animation::Target;
use crate::model::viewmodel::{
    BindingDef, BindingTarget, ComponentInstanceDef, NumberFormat, OverrideDef, ViewModelDef,
    ViewModelPropDef,
};
use crate::text::truncate_utf8;

pub(crate) fn view_models(
    objs: &[Object],
    children: &HashMap<u32, Vec<usize>>,
) -> (Vec<ViewModelDef>, HashMap<u32, usize>) {
    let mut defs = Vec::new();
    let mut by_id = HashMap::new();
    for o in objs.iter().filter(|o| o.type_key == types::VIEW_MODEL) {
        let mut props_list = Vec::new();
        for &idx in children.get(&o.id()).into_iter().flatten() {
            let c = &objs[idx];
            if c.type_key != types::VIEW_MODEL_PROPERTY {
                continue;
            }
            let kind =
                ViewModelKind::from_u32(c.uint(props::VM_KIND)).unwrap_or(ViewModelKind::Number);
            let enum_values: Vec<String> = c
                .string(props::ENUM_VALUES)
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            let mut string_val = c.string(props::STRING_VALUE).to_owned();
            let number_val = c.float(props::NUMBER_VALUE);
            if kind == ViewModelKind::EnumKind && string_val.is_empty() && !enum_values.is_empty() {
                let i = (number_val.max(0.0) as usize).min(enum_values.len() - 1);
                string_val = enum_values[i].clone();
            }
            props_list.push(ViewModelPropDef {
                id: c.id(),
                name: c.string(props::NAME).to_owned(),
                kind,
                number_val,
                bool_val: matches!(c.get(props::BOOL_DEFAULT), Some(Value::Bool(true))),
                string_val,
                color_val: c.color(props::COLOR_DEFAULT),
                enum_values,
            });
        }
        by_id.insert(o.id(), defs.len());
        defs.push(ViewModelDef { props: props_list });
    }
    (defs, by_id)
}

fn prop_key_for_name(name: &str) -> Option<u32> {
    Some(u32::from(match name {
        "x" => props::X,
        "y" => props::Y,
        "rotation" => props::ROTATION,
        "scaleX" => props::SCALE_X,
        "scaleY" => props::SCALE_Y,
        "originX" => props::ORIGIN_X,
        "originY" => props::ORIGIN_Y,
        "opacity" => props::OPACITY,
        "width" => props::WIDTH,
        "height" => props::HEIGHT,
        "cornerRadius" => props::CORNER_RADIUS,
        "color" => props::COLOR,
        "thickness" => props::THICKNESS,
        "start" => props::START,
        "end" => props::END,
        "offset" => props::OFFSET,
        "position" => props::POSITION,
        "fontSize" => props::FONT_SIZE,
        "lineHeight" => props::LINE_HEIGHT,
        "letterSpacing" => props::LETTER_SPACING,
        "blurRadius" => props::BLUR_RADIUS,
        "offsetX" => props::OFFSET_X,
        "offsetY" => props::OFFSET_Y,
        "spread" => props::SPREAD,
        _ => return None,
    }))
}

/// Longest separator kept, in bytes: it repeats every three digits, in every frame of a count.
const MAX_SEPARATOR: usize = 8;

fn separator(binding: &Object, key: u16) -> String {
    truncate_utf8(binding.string(key), MAX_SEPARATOR).to_owned()
}

/// Ids of the bindings whose `progress` an animation keys. One scan of the file, for every artboard.
pub(crate) fn counted_bindings(objs: &[Object]) -> HashSet<u32> {
    objs.iter()
        .filter(|o| o.type_key == types::KEYED_PROPERTY)
        .filter(|o| o.uint(props::PROPERTY) == u32::from(props::PROGRESS))
        .filter_map(|o| o.reference(props::OBJECT_ID))
        .collect()
}

pub(crate) fn collect_bindings(
    objs: &[Object],
    children: &HashMap<u32, Vec<usize>>,
    counted: &HashSet<u32>,
    board_id: u32,
    slots: &mut Slots,
    text_run_slots: &HashMap<u32, usize>,
) -> Vec<BindingDef> {
    let mut out = Vec::new();
    let mut stack = vec![(board_id, 0usize)];
    while let Some((oid, depth)) = stack.pop() {
        if depth >= 256 {
            continue;
        }
        for &ci in children.get(&oid).into_iter().flatten() {
            let child = &objs[ci];
            if child.type_key == types::PROPERTY_BINDING {
                let Some(vm_prop_id) = child.reference(props::VM_PROPERTY_ID) else {
                    continue;
                };
                let dir = BindingDir::from_u32(child.uint(props::BINDING_DIR))
                    .unwrap_or(BindingDir::VmToTarget);
                let name = child.string(props::TARGET_PROPERTY).trim();
                let target = if name == "text"
                    && let Some(&slot) = text_run_slots.get(&oid)
                {
                    BindingTarget::TextRunString(slot)
                } else if let Some(sm_name) = name.strip_prefix("input:") {
                    BindingTarget::SmInput(sm_name.to_owned())
                } else if let Some(pk) = prop_key_for_name(name)
                    && let Some(t) = slots.target(oid, pk)
                {
                    match t {
                        Target::Float(i) => BindingTarget::FloatSlot(i),
                        Target::Color(i) => BindingTarget::ColorSlot(i),
                    }
                } else if oid == board_id && !name.is_empty() {
                    BindingTarget::SmInput(name.to_owned())
                } else {
                    continue;
                };
                let counts = child.get(props::PROGRESS).is_some() || counted.contains(&child.id());
                out.push(BindingDef {
                    vm_prop_id,
                    dir,
                    target,
                    from: child.float(props::FROM_VALUE),
                    progress: counts.then(|| slots.float(child, props::PROGRESS)),
                    format: NumberFormat {
                        decimals: match child.get(props::DECIMALS) {
                            Some(Value::Uint(d)) => Some(*d as usize),
                            _ => None,
                        },
                        group: separator(child, props::GROUP_SEPARATOR),
                        decimal: separator(child, props::DECIMAL_SEPARATOR),
                    },
                });
            } else {
                stack.push((child.id(), depth + 1));
            }
        }
    }
    out
}

impl SceneBuilder<'_> {
    pub(super) fn build_component(&mut self, o: &Object) -> Option<ComponentInstanceDef> {
        let artboard_id = o.reference(props::ARTBOARD_ID)?;
        let mut overrides = Vec::new();
        for c in self.children_of(o) {
            if c.type_key != types::VIEW_MODEL_OVERRIDE {
                continue;
            }
            let Some(vm_prop_id) = c.reference(props::VM_PROPERTY_ID) else {
                continue;
            };
            let number_val = match c.get(props::NUMBER_VALUE) {
                Some(Value::Float(v)) => Some(*v),
                _ => None,
            };
            let bool_val = match c.get(props::BOOL_DEFAULT) {
                Some(Value::Bool(v)) => Some(*v),
                _ => None,
            };
            let string_val = match c.get(props::STRING_VALUE) {
                Some(Value::String(v)) => Some(v.clone()),
                _ => None,
            };
            let color_val = match c.get(props::COLOR_DEFAULT) {
                Some(Value::Color(v)) => Some(*v),
                _ => None,
            };
            overrides.push(OverrideDef {
                vm_prop_id,
                number_val,
                bool_val,
                string_val,
                color_val,
            });
        }
        let child_idx = self.component_count;
        self.component_count += 1;
        Some(ComponentInstanceDef {
            name: o.string(props::NAME).to_owned(),
            artboard_id,
            target_artboard: None,
            target_size: None,
            state_machine: o.string(props::STATE_MACHINE_NAME).to_owned(),
            time_scale: o.float(props::TIME_SCALE),
            time_offset: o.float(props::TIME_OFFSET),
            view_model_id: o.reference(props::VIEW_MODEL_ID),
            overrides,
            child_idx,
        })
    }
}
