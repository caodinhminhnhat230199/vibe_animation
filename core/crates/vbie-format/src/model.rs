//! Format v1 document model, shared by the binary and JSON encodings.

use serde::Deserialize;
use vbie_schema::{DefaultValue, prop_def, props, type_def};

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_OBJECTS: usize = 100_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Uint(u32),
    Float(f32),
    Color(u32),
    String(String),
    Bytes(Vec<u8>),
    Bool(bool),
    Id(u32),
    Enum(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub key: u16,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub type_key: u16,
    pub properties: Vec<Property>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub min_runtime: Version,
    pub objects: Vec<Object>,
}

/// What a reader skipped or dropped while loading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoadReport {
    pub source_version: Version,
    pub unknown_types: u32,
    pub unknown_properties: u32,
    pub dropped_objects: u32,
}

impl Document {
    /// `min_runtime` raised to the newest `since` of every type, property and enum value
    /// the document uses, skippable ones excluded (old runtimes skip them): what the
    /// writers put as `minRuntime`.
    pub(crate) fn required_runtime(&self) -> Version {
        self.newest_since(false).max(self.min_runtime)
    }

    /// The newest `since` of every entry the document uses, skippable ones included, at
    /// least 1.0 and `required_runtime`: what the writers put as `version`.
    pub(crate) fn format_version(&self) -> Version {
        let v1_0 = Version { major: 1, minor: 0 };
        self.newest_since(true)
            .max(v1_0)
            .max(self.required_runtime())
    }

    fn newest_since(&self, skippable: bool) -> Version {
        let v = |(major, minor)| Version { major, minor };
        let mut out = Version::default();
        for o in &self.objects {
            match type_def(o.type_key) {
                Some(t) if t.skippable && !skippable => continue,
                Some(t) => out = out.max(v(t.since)),
                None => {}
            }
            for p in &o.properties {
                let Some(d) = prop_def(p.key) else { continue };
                if d.skippable && !skippable {
                    continue;
                }
                out = out.max(v(d.since));
                if let Value::Enum(n) = p.value {
                    let e = d.enum_values.iter().find(|e| e.value == n);
                    out = out.max(e.map_or(out, |e| v(e.since)));
                }
            }
        }
        out
    }
}

impl Object {
    pub fn get(&self, key: u16) -> Option<&Value> {
        self.properties
            .iter()
            .find(|p| p.key == key)
            .map(|p| &p.value)
    }

    /// The object id, or 0 when absent.
    pub fn id(&self) -> u32 {
        self.reference(props::ID).unwrap_or(0)
    }

    pub fn parent_id(&self) -> Option<u32> {
        self.reference(props::PARENT_ID)
    }

    pub fn reference(&self, key: u16) -> Option<u32> {
        match self.get(key) {
            Some(Value::Id(v)) => Some(*v),
            _ => None,
        }
    }

    fn default_of(key: u16) -> DefaultValue {
        prop_def(key).map_or(DefaultValue::None, |p| p.default)
    }

    pub fn float(&self, key: u16) -> f32 {
        match self.get(key) {
            Some(Value::Float(v)) => *v,
            _ => match Self::default_of(key) {
                DefaultValue::Float(v) => v,
                _ => 0.0,
            },
        }
    }

    pub fn uint(&self, key: u16) -> u32 {
        match self.get(key) {
            Some(Value::Uint(v) | Value::Id(v) | Value::Enum(v)) => *v,
            _ => match Self::default_of(key) {
                DefaultValue::Uint(v) | DefaultValue::Enum(v) => v,
                _ => 0,
            },
        }
    }

    pub fn color(&self, key: u16) -> u32 {
        match self.get(key) {
            Some(Value::Color(v)) => *v,
            _ => match Self::default_of(key) {
                DefaultValue::Color(v) => v,
                _ => 0,
            },
        }
    }

    pub fn string(&self, key: u16) -> &str {
        match self.get(key) {
            Some(Value::String(v)) => v,
            _ => match Self::default_of(key) {
                DefaultValue::String(v) => v,
                _ => "",
            },
        }
    }
}
