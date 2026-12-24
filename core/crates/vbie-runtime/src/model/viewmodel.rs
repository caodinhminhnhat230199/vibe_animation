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
    /// Format 1.10: float slot placing a number between `from` (0) and its value (1); `None` when
    /// the file neither stores nor keys `progress`, so the value is written once per advance.
    pub progress: Option<usize>,
    pub from: f32,
    pub format: NumberFormat,
}

/// How a number reads as text (format 1.10).
#[derive(Clone, Debug)]
pub(crate) struct NumberFormat {
    pub decimals: Option<usize>,
    pub group: String,
    pub decimal: String,
}

/// Digits an `f32` cannot fill anyway.
const MAX_DECIMALS: usize = 6;

impl BindingDef {
    /// The number the target shows while the count is at `progress`.
    pub fn counted(&self, value: f32, progress: f32) -> f64 {
        let (from, value) = (f64::from(self.from), f64::from(value));
        // Exact at both ends, so a finished count shows the host's own number.
        from * (1.0 - f64::from(progress)) + value * f64::from(progress)
    }

    /// The counted number as text. Without `decimals` the text keeps as many decimals as `value`
    /// has, so a count towards a whole number stays whole.
    pub fn text(&self, value: f32, progress: f32) -> String {
        let format = &self.format;
        let shortest = value.to_string();
        let decimals = format.decimals.map_or_else(
            || shortest.split_once('.').map_or(0, |(_, d)| d.len()),
            |d| d.min(MAX_DECIMALS),
        );
        let text = if progress == 1.0 && format.decimals.is_none() {
            shortest
        } else {
            format!("{:.decimals$}", self.counted(value, progress))
        };
        let digits = text.trim_start_matches('-');
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        let mut out = String::with_capacity(text.len() + 8);
        // `-0.4` rounds to `-0`; drop that sign.
        if text.starts_with('-') && digits.bytes().any(|b| matches!(b, b'1'..=b'9')) {
            out.push('-');
        }
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i).is_multiple_of(3) {
                out.push_str(&format.group);
            }
            out.push(c);
        }
        if !fraction.is_empty() {
            out.push_str(&format.decimal);
            out.push_str(fraction);
        }
        out
    }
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
