use serde::Deserialize;
use serde_json::Value;

use crate::error::FormatError;
use crate::object::{KNOWN_TYPES, Object};
use crate::validate::validate;

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_OBJECTS: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
}

pub const SUPPORTED: Version = Version { major: 0, minor: 1 };

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub version: Version,
    pub objects: Vec<Object>,
}

#[derive(Deserialize)]
struct Raw {
    format: String,
    version: Version,
    objects: Vec<Value>,
}

/// Parses and validates a `.vbie.json` file. A returned `Document` is always valid.
pub fn parse_json(bytes: &[u8]) -> Result<Document, FormatError> {
    if bytes.len() > MAX_BYTES {
        return Err(FormatError::TooLarge { bytes: bytes.len() });
    }
    let raw: Raw = serde_json::from_slice(bytes).map_err(|e| FormatError::Json(e.to_string()))?;
    if raw.format != "vbie" {
        return Err(FormatError::WrongFormat);
    }
    let v = raw.version;
    if v.major != SUPPORTED.major || v.minor > SUPPORTED.minor {
        return Err(FormatError::UnsupportedVersion(v));
    }
    if raw.objects.len() > MAX_OBJECTS {
        return Err(FormatError::TooManyObjects(raw.objects.len()));
    }
    let objects = raw
        .objects
        .into_iter()
        .map(to_object)
        .collect::<Result<Vec<_>, _>>()?;
    let doc = Document {
        version: v,
        objects,
    };
    validate(&doc)?;
    Ok(doc)
}

/// Checks the `type` first so an unknown type reports `UnsupportedType` with its id.
fn to_object(value: Value) -> Result<Object, FormatError> {
    let type_name = value.get("type").and_then(Value::as_str).unwrap_or("");
    if !KNOWN_TYPES.contains(&type_name) && !type_name.is_empty() {
        let id = value
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0);
        return Err(FormatError::UnsupportedType {
            id,
            type_name: type_name.to_owned(),
        });
    }
    serde_json::from_value(value).map_err(|e| FormatError::Json(e.to_string()))
}
