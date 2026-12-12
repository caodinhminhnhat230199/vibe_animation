//! Binary `.vbie` reader and writer (format v1).

use vbie_schema::{FORMAT_MAJOR, FORMAT_MINOR, Kind, PropDef, prop_def, props, type_def};

use crate::error::FormatError;
use crate::model::{
    Document, LoadReport, MAX_BYTES, MAX_OBJECTS, Object, Property, Value, Version,
};
use crate::varuint::{read_varuint, write_varuint};

const MAGIC: &[u8; 4] = b"VBIE";
const HEADER_LEN: usize = 16;

/// Reads a `.vbie` file. Unknown types and properties are skipped and counted.
pub fn read_binary(bytes: &[u8]) -> Result<(Document, LoadReport), FormatError> {
    let (mut doc, mut report, skipped) = read_with_skipped(bytes)?;
    crate::check::check(&mut doc, &mut report, &skipped)?;
    Ok((doc, report))
}

/// Like `read_binary`, plus the ids of skipped (unknown-type) objects when decodable.
pub(crate) fn read_with_skipped(
    bytes: &[u8],
) -> Result<(Document, LoadReport, Vec<u32>), FormatError> {
    if bytes.len() > MAX_BYTES {
        return Err(FormatError::TooLarge { bytes: bytes.len() });
    }
    if bytes.len() < HEADER_LEN {
        return Err(FormatError::Truncated { offset: 0 });
    }
    if &bytes[..4] != MAGIC {
        return Err(FormatError::WrongFormat);
    }
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let source = Version {
        major: u16_at(4),
        minor: u16_at(6),
    };
    let min_runtime = Version {
        major: u16_at(8),
        minor: u16_at(10),
    };
    let supported = Version {
        major: FORMAT_MAJOR,
        minor: FORMAT_MINOR,
    };
    if source.major != FORMAT_MAJOR {
        return Err(FormatError::UnsupportedVersion(source));
    }
    if min_runtime > supported {
        return Err(FormatError::UnsupportedVersion(min_runtime));
    }
    let flags = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    if flags != 0 {
        return Err(FormatError::UnsupportedFlags(flags));
    }

    let mut pos = HEADER_LEN;
    let count = read_varuint(bytes, &mut pos)? as usize;
    if count > MAX_OBJECTS {
        return Err(FormatError::TooManyObjects(count));
    }
    check_count(count, bytes, pos)?;
    let mut report = LoadReport {
        source_version: source,
        ..LoadReport::default()
    };
    let mut skipped = Vec::new();
    let mut objects = Vec::with_capacity(count);
    for _ in 0..count {
        if let Some(o) = read_object(bytes, &mut pos, &mut report, &mut skipped)? {
            objects.push(o);
        }
    }
    if pos != bytes.len() {
        return Err(FormatError::TrailingBytes { offset: pos });
    }
    Ok((
        Document {
            min_runtime,
            objects,
        },
        report,
        skipped,
    ))
}

/// Every counted item takes at least 2 bytes, so a count beyond that cannot be honest.
fn check_count(count: usize, bytes: &[u8], pos: usize) -> Result<(), FormatError> {
    if count > (bytes.len() - pos) / 2 {
        return Err(FormatError::Truncated { offset: pos });
    }
    Ok(())
}

fn read_object(
    bytes: &[u8],
    pos: &mut usize,
    report: &mut LoadReport,
    skipped: &mut Vec<u32>,
) -> Result<Option<Object>, FormatError> {
    let type_key = read_varuint(bytes, pos)?;
    let known_type = u16::try_from(type_key)
        .ok()
        .filter(|k| type_def(*k).is_some());
    let n = read_varuint(bytes, pos)? as usize;
    check_count(n, bytes, *pos)?;
    // Only the id and owned properties are kept, so memory is bounded by the registry,
    // not by the property count: buffering stops after the first duplicate (an error).
    let mut id_slice = None;
    let mut owned: Vec<(&'static PropDef, &[u8])> = Vec::new();
    let mut has_dup = false;
    let mut unknown = 0u32;
    for _ in 0..n {
        let key = read_varuint(bytes, pos)?;
        let len = read_varuint(bytes, pos)? as usize;
        if len > bytes.len() - *pos {
            return Err(FormatError::Truncated { offset: *pos });
        }
        let slice = &bytes[*pos..*pos + len];
        *pos += len;
        if key == u32::from(props::ID) && id_slice.is_none() {
            id_slice = Some(slice);
        }
        let Some(tk) = known_type else { continue };
        match u16::try_from(key)
            .ok()
            .and_then(prop_def)
            .filter(|d| d.owned_by(tk))
        {
            Some(def) if !has_dup => {
                has_dup = owned.iter().any(|(d, _)| d.key == def.key);
                owned.push((def, slice));
            }
            Some(_) => {}
            None => unknown += 1,
        }
    }
    let Some(type_key) = known_type else {
        report.unknown_types += 1;
        skipped.extend(id_slice.and_then(decode_uint));
        return Ok(None);
    };
    report.unknown_properties += unknown;
    let id = match id_slice {
        None => {
            return Err(FormatError::MissingProperty { id: 0, field: "id" });
        }
        Some(s) => decode_uint(s).ok_or(FormatError::BadValue { id: 0, field: "id" })?,
    };
    let mut properties: Vec<Property> = Vec::with_capacity(owned.len());
    for (def, slice) in owned {
        if properties.iter().any(|p| p.key == def.key) {
            return Err(FormatError::DuplicateProperty {
                id,
                field: def.name,
            });
        }
        properties.push(Property {
            key: def.key,
            value: decode_value(def, slice, id)?,
        });
    }
    Ok(Some(Object {
        type_key,
        properties,
    }))
}

/// A varuint filling the whole slice.
fn decode_uint(slice: &[u8]) -> Option<u32> {
    let mut p = 0;
    read_varuint(slice, &mut p)
        .ok()
        .filter(|_| p == slice.len())
}

fn decode_value(def: &PropDef, s: &[u8], id: u32) -> Result<Value, FormatError> {
    let bad = FormatError::BadValue {
        id,
        field: def.name,
    };
    let word = || <[u8; 4]>::try_from(s).ok();
    Ok(match def.kind {
        Kind::Uint => Value::Uint(decode_uint(s).ok_or(bad)?),
        Kind::Id => Value::Id(decode_uint(s).ok_or(bad)?),
        Kind::Enum => {
            let v = decode_uint(s).ok_or_else(|| bad.clone())?;
            if !def.enum_values.iter().any(|e| e.value == v) {
                return Err(bad);
            }
            Value::Enum(v)
        }
        Kind::Float => {
            let f = f32::from_le_bytes(word().ok_or(bad)?);
            if !f.is_finite() {
                return Err(FormatError::InvalidNumber {
                    id,
                    field: def.name,
                });
            }
            Value::Float(f)
        }
        Kind::Color => Value::Color(u32::from_le_bytes(word().ok_or(bad)?)),
        Kind::Bool => match s {
            [0] => Value::Bool(false),
            [1] => Value::Bool(true),
            _ => return Err(bad),
        },
        Kind::String => Value::String(String::from_utf8(s.to_vec()).map_err(|_| bad)?),
        Kind::Bytes => Value::Bytes(s.to_vec()),
    })
}

/// Writes `Document::format_version` and `Document::required_runtime`, objects and
/// properties in stored order.
pub fn write_binary(doc: &Document) -> Vec<u8> {
    let mut out = Vec::from(*MAGIC);
    let version = doc.format_version();
    let min_runtime = doc.required_runtime();
    for n in [
        version.major,
        version.minor,
        min_runtime.major,
        min_runtime.minor,
    ] {
        out.extend(n.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes());
    write_varuint(&mut out, doc.objects.len() as u32);
    let mut value = Vec::new();
    for o in &doc.objects {
        write_varuint(&mut out, u32::from(o.type_key));
        write_varuint(&mut out, o.properties.len() as u32);
        for p in &o.properties {
            value.clear();
            encode_value(&p.value, &mut value);
            write_varuint(&mut out, u32::from(p.key));
            write_varuint(&mut out, value.len() as u32);
            out.extend(&value);
        }
    }
    out
}

fn encode_value(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Uint(n) | Value::Id(n) | Value::Enum(n) => write_varuint(out, *n),
        Value::Float(f) => out.extend(f.to_le_bytes()),
        Value::Color(c) => out.extend(c.to_le_bytes()),
        Value::Bool(b) => out.push(u8::from(*b)),
        Value::String(s) => out.extend(s.as_bytes()),
        Value::Bytes(b) => out.extend(b),
    }
}
