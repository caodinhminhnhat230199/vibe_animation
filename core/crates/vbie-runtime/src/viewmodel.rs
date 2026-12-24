//! Runtime ViewModel store and JSON metadata (format 1.8).

use std::collections::HashMap;
use std::fmt::Write as _;

use vbie_schema::ViewModelKind;

use crate::model::viewmodel::{OverrideDef, ViewModelDef};

mod bindings;

#[derive(Debug, Clone, PartialEq)]
pub struct VmPropInfo {
    pub name: String,
    pub kind: ViewModelKind,
    pub number_val: f32,
    pub bool_val: bool,
    pub string_val: String,
    pub color_val: u32,
    pub enum_values: Vec<String>,
}

#[derive(Clone, Debug)]
struct VmSlot {
    name: String,
    kind: ViewModelKind,
    number_val: f32,
    bool_val: bool,
    string_val: String,
    color_val: u32,
    enum_values: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ViewModelStore {
    def_idx: Option<usize>,
    slots: Vec<VmSlot>,
    by_id: HashMap<u32, usize>,
    by_name: HashMap<String, usize>,
    pending_triggers: Vec<bool>,
}

impl ViewModelStore {
    pub fn empty() -> Self {
        Self {
            def_idx: None,
            slots: Vec::new(),
            by_id: HashMap::new(),
            by_name: HashMap::new(),
            pending_triggers: Vec::new(),
        }
    }

    pub fn new(def_idx: Option<usize>, defs: &[ViewModelDef], overrides: &[OverrideDef]) -> Self {
        let Some(idx) = def_idx.filter(|&i| i < defs.len()) else {
            return Self::empty();
        };
        let def = &defs[idx];
        let mut slots = Vec::with_capacity(def.props.len());
        let mut by_id = HashMap::with_capacity(def.props.len());
        let mut by_name = HashMap::with_capacity(def.props.len());
        for (i, p) in def.props.iter().enumerate() {
            by_id.insert(p.id, i);
            if !p.name.is_empty() {
                by_name.insert(p.name.clone(), i);
            }
            slots.push(VmSlot {
                name: p.name.clone(),
                kind: p.kind,
                number_val: p.number_val,
                bool_val: p.bool_val,
                string_val: p.string_val.clone(),
                color_val: p.color_val,
                enum_values: p.enum_values.clone(),
            });
        }
        let n = slots.len();
        let mut store = Self {
            def_idx: Some(idx),
            slots,
            by_id,
            by_name,
            pending_triggers: vec![false; n],
        };
        store.apply_overrides(overrides);
        store
    }

    pub fn reset(&mut self, defs: &[ViewModelDef], overrides: &[OverrideDef]) {
        let Some(idx) = self.def_idx.filter(|&i| i < defs.len()) else {
            return;
        };
        let def = &defs[idx];
        for (slot, p) in self.slots.iter_mut().zip(&def.props) {
            slot.number_val = p.number_val;
            slot.bool_val = p.bool_val;
            slot.string_val = p.string_val.clone();
            slot.color_val = p.color_val;
        }
        self.pending_triggers.fill(false);
        self.apply_overrides(overrides);
    }

    pub fn apply_overrides(&mut self, overrides: &[OverrideDef]) {
        for ov in overrides {
            let Some(&i) = self.by_id.get(&ov.vm_prop_id) else {
                continue;
            };
            let s = &mut self.slots[i];
            if let Some(v) = ov.number_val
                && v.is_finite()
            {
                s.number_val = v;
                if s.kind == ViewModelKind::EnumKind && !s.enum_values.is_empty() {
                    let ei = (v.max(0.0) as usize).min(s.enum_values.len() - 1);
                    s.string_val = s.enum_values[ei].clone();
                }
            }
            if let Some(v) = ov.bool_val {
                s.bool_val = v;
            }
            if let Some(v) = &ov.string_val {
                if s.kind == ViewModelKind::EnumKind {
                    if let Some(pos) = s.enum_values.iter().position(|e| e == v) {
                        s.number_val = pos as f32;
                        s.string_val = v.clone();
                    }
                } else {
                    s.string_val = v.clone();
                }
            }
            if let Some(v) = ov.color_val {
                s.color_val = v;
            }
        }
    }

    pub fn properties(&self) -> Vec<VmPropInfo> {
        self.slots
            .iter()
            .map(|s| VmPropInfo {
                name: s.name.clone(),
                kind: s.kind,
                number_val: s.number_val,
                bool_val: s.bool_val,
                string_val: s.string_val.clone(),
                color_val: s.color_val,
                enum_values: s.enum_values.clone(),
            })
            .collect()
    }

    pub fn set_number(&mut self, name: &str, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        let Some(&i) = self.by_name.get(name) else {
            return false;
        };
        let s = &mut self.slots[i];
        match s.kind {
            ViewModelKind::Number => {
                s.number_val = value;
                true
            }
            ViewModelKind::EnumKind => {
                if s.enum_values.is_empty() {
                    return false;
                }
                let idx = value.round().clamp(0.0, (s.enum_values.len() - 1) as f32) as usize;
                s.number_val = idx as f32;
                s.string_val = s.enum_values[idx].clone();
                true
            }
            _ => false,
        }
    }

    pub fn get_number(&self, name: &str) -> Option<f32> {
        let s = self.slots.get(*self.by_name.get(name)?)?;
        matches!(s.kind, ViewModelKind::Number | ViewModelKind::EnumKind).then_some(s.number_val)
    }

    pub fn set_bool(&mut self, name: &str, value: bool) -> bool {
        let Some(&i) = self.by_name.get(name) else {
            return false;
        };
        let s = &mut self.slots[i];
        if s.kind != ViewModelKind::Boolean {
            return false;
        }
        s.bool_val = value;
        true
    }

    pub fn get_bool(&self, name: &str) -> Option<bool> {
        let s = self.slots.get(*self.by_name.get(name)?)?;
        (s.kind == ViewModelKind::Boolean).then_some(s.bool_val)
    }

    pub fn set_string(&mut self, name: &str, value: &str) -> bool {
        let Some(&i) = self.by_name.get(name) else {
            return false;
        };
        let s = &mut self.slots[i];
        match s.kind {
            ViewModelKind::String => {
                s.string_val = value.to_owned();
                true
            }
            ViewModelKind::EnumKind => {
                let Some(pos) = s.enum_values.iter().position(|e| e == value) else {
                    return false;
                };
                s.number_val = pos as f32;
                s.string_val = value.to_owned();
                true
            }
            _ => false,
        }
    }

    pub fn get_string(&self, name: &str) -> Option<&str> {
        let s = self.slots.get(*self.by_name.get(name)?)?;
        matches!(s.kind, ViewModelKind::String | ViewModelKind::EnumKind)
            .then_some(s.string_val.as_str())
    }

    pub fn set_color(&mut self, name: &str, value: u32) -> bool {
        let Some(&i) = self.by_name.get(name) else {
            return false;
        };
        let s = &mut self.slots[i];
        if s.kind != ViewModelKind::Color {
            return false;
        }
        s.color_val = value;
        true
    }

    pub fn get_color(&self, name: &str) -> Option<u32> {
        let s = self.slots.get(*self.by_name.get(name)?)?;
        (s.kind == ViewModelKind::Color).then_some(s.color_val)
    }

    pub fn fire_trigger(&mut self, name: &str) -> bool {
        let Some(&i) = self.by_name.get(name) else {
            return false;
        };
        if self.slots[i].kind != ViewModelKind::Trigger {
            return false;
        }
        self.pending_triggers[i] = true;
        true
    }
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Serializes `VmPropInfo` list as compact JSON matching the cross-runtime contract.
pub fn vm_properties_json(props: &[VmPropInfo]) -> String {
    let mut out = String::from("[");
    for (i, p) in props.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let kind = match p.kind {
            ViewModelKind::Number => "number",
            ViewModelKind::Boolean => "boolean",
            ViewModelKind::String => "string",
            ViewModelKind::Color => "color",
            ViewModelKind::Trigger => "trigger",
            ViewModelKind::EnumKind => "enumKind",
        };
        out.push_str("{\"name\":");
        push_json_str(&mut out, &p.name);
        out.push_str(",\"kind\":\"");
        out.push_str(kind);
        out.push_str("\",\"value\":");
        match p.kind {
            ViewModelKind::Number => {
                let _ = write!(
                    out,
                    "{}",
                    if p.number_val.is_finite() {
                        p.number_val
                    } else {
                        0.0
                    }
                );
            }
            ViewModelKind::Boolean => {
                out.push_str(if p.bool_val { "true" } else { "false" });
            }
            ViewModelKind::String | ViewModelKind::EnumKind => {
                push_json_str(&mut out, &p.string_val);
            }
            ViewModelKind::Color => {
                let _ = write!(out, "{}", p.color_val);
            }
            ViewModelKind::Trigger => {
                out.push_str("null");
            }
        }
        if !p.enum_values.is_empty() {
            out.push_str(",\"enumValues\":[");
            for (j, ev) in p.enum_values.iter().enumerate() {
                if j > 0 {
                    out.push(',');
                }
                push_json_str(&mut out, ev);
            }
            out.push(']');
        }
        out.push('}');
    }
    out.push(']');
    out
}
