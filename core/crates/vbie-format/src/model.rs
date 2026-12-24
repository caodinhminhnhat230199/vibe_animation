//! Format v1 document model, shared by the binary and JSON encodings.

use serde::Deserialize;
use vbie_schema::{DefaultValue, PropDef, prop_def, props, type_def, types};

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
    /// the document uses, skippable ones excluded (runtimes older than their group skip
    /// them): what the writers put as `minRuntime`.
    pub fn required_runtime(&self) -> Version {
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

    fn newest_since(&self, all: bool) -> Version {
        let mut out = Version::default();
        for o in &self.objects {
            if let Some(t) = type_def(o.type_key).filter(|t| all || !t.skippable) {
                out = out.max(version(t.since));
            }
            for p in &o.properties {
                if let Some(d) = prop_def(p.key) {
                    out = out.max(prop_since(d, &p.value, all));
                }
            }
            // A keyed property is used although no object stores it.
            if o.type_key == types::KEYED_PROPERTY
                && let Ok(key) = u16::try_from(o.uint(props::PROPERTY))
                && let Some(d) = prop_def(key).filter(|d| all || !d.skippable)
            {
                out = out.max(version(d.since));
            }
        }
        out
    }
}

fn version((major, minor): (u16, u16)) -> Version {
    Version { major, minor }
}

/// The newest `since` one property value uses: its property and its enum value. Unless
/// `all`, a skippable property and the enum values it came with count as nothing; an enum
/// value added later counts.
fn prop_since(d: &PropDef, value: &Value, all: bool) -> Version {
    let mut out = Version::default();
    if all || !d.skippable {
        out = version(d.since);
    }
    if let Value::Enum(n) = value {
        let e = d.enum_values.iter().find(|e| e.value == *n);
        if let Some(e) = e.filter(|e| all || !d.skippable || e.since > d.since) {
            out = out.max(version(e.since));
        }
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;
    use vbie_schema::{EnumValue, Kind, types};

    /// `pointerEvent` as a registry with format 1.2 and a `ListenerEvent` value added in
    /// 1.2 would generate it.
    static POINTER_EVENT_1_2: PropDef = PropDef {
        key: props::POINTER_EVENT,
        name: "pointerEvent",
        kind: Kind::Enum,
        owners: &[types::LISTENER],
        required: false,
        default: DefaultValue::Enum(0),
        enum_values: &[
            EnumValue {
                name: "down",
                value: 0,
                since: (1, 1),
            },
            EnumValue {
                name: "hover",
                value: 5,
                since: (1, 2),
            },
        ],
        targets: &[],
        targets_text: "",
        json_property_name: false,
        since: (1, 1),
        skippable: true,
    };

    #[test]
    fn later_enum_values_of_a_skippable_group_raise_min_runtime() {
        let d = &POINTER_EVENT_1_2;
        assert_eq!(prop_since(d, &Value::Enum(0), false), Version::default());
        assert_eq!(prop_since(d, &Value::Enum(5), false), version((1, 2)));
        assert_eq!(prop_since(d, &Value::Enum(0), true), version((1, 1)));
    }
}
