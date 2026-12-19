//! Immutable ViewModel and ComponentInstance model structures (format 1.8).

use vbie_schema::{BindingDir, ViewModelKind};

#[derive(Clone, Debug)]
pub(crate) struct ViewModelPropDef {
    pub id: u32,
    pub name: String,
    pub kind: ViewModelKind,
    pub number_val: f32,
    pub bool_val: bool,
    pub string_val: String,
    pub color_val: u32,
    pub enum_values: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ViewModelDef {
    pub props: Vec<ViewModelPropDef>,
}

#[derive(Clone, Debug)]
pub(crate) enum BindingTarget {
    FloatSlot(usize),
    ColorSlot(usize),
    TextRunString(usize),
    SmInput(String),
}

#[derive(Clone, Debug)]
pub(crate) struct BindingDef {
    pub vm_prop_id: u32,
    pub dir: BindingDir,
    pub target: BindingTarget,
}

#[derive(Clone, Debug)]
pub(crate) struct OverrideDef {
    pub vm_prop_id: u32,
    pub number_val: Option<f32>,
    pub bool_val: Option<bool>,
    pub string_val: Option<String>,
    pub color_val: Option<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct ComponentInstanceDef {
    pub name: String,
    pub artboard_id: u32,
    pub target_artboard: Option<usize>,
    pub target_size: Option<[f32; 2]>,
    pub state_machine: String,
    /// Format 1.9: the component's clock runs at `time_scale` × the parent's, starting `time_offset` s in.
    pub time_scale: f32,
    pub time_offset: f32,
    pub view_model_id: Option<u32>,
    pub overrides: Vec<OverrideDef>,
    pub child_idx: usize,
}
