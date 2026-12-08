//! JSON `.vbie.json` reader and writer (format v1, with P0 0.1 migration).

use std::fmt::Write;

use serde::Deserializer;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use vbie_schema::{
    FORMAT_MAJOR, FORMAT_MINOR, Kind, PropDef, prop_by_name, prop_def, type_by_name, type_def,
};

use crate::base64;
use crate::color::parse_color;
use crate::error::FormatError;
use crate::model::{
    Document, LoadReport, MAX_BYTES, MAX_OBJECTS, Object, Property, Value, Version,
};

/// Reads a `.vbie.json` file. Unknown types and fields are skipped and counted.
pub fn read_json(bytes: &[u8]) -> Result<(Document, LoadReport), FormatError> {
    let (mut doc, mut report, skipped) = read_with_skipped(bytes)?;
    crate::check::check(&mut doc, &mut report, &skipped)?;
    Ok((doc, report))
}

#[derive(Default)]
struct State {
    report: LoadReport,
    skipped: Vec<u32>,
    objects: Vec<Object>,
    seen: usize,
    has_objects: bool,
    format_ok: bool,
    version: Option<Version>,
    min_runtime: Option<Version>,
    err: Option<FormatError>,
}

impl State {
    /// Stashes a domain error and returns a serde error to abort parsing.
    fn fail<E: de::Error>(&mut self, e: FormatError) -> E {
        let msg = e.to_string();
        self.err = Some(e);
        E::custom(msg)
    }
}

/// Like `read_json`, plus the ids of skipped (unknown-type) objects when decodable.
pub(crate) fn read_with_skipped(
    bytes: &[u8],
) -> Result<(Document, LoadReport, Vec<u32>), FormatError> {
    if bytes.len() > MAX_BYTES {
        return Err(FormatError::TooLarge { bytes: bytes.len() });
    }
    let mut st = State::default();
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let res = de.deserialize_map(Root(&mut st)).and_then(|()| de.end());
    if let Err(e) = res {
        return Err(st
            .err
            .take()
            .unwrap_or_else(|| FormatError::Json(e.to_string())));
    }
    if !st.format_ok {
        return Err(FormatError::WrongFormat);
    }
    if !st.has_objects {
        return Err(FormatError::Json("missing \"objects\"".into()));
    }
    let version = st
        .version
        .ok_or_else(|| FormatError::Json("missing \"version\"".into()))?;
    let supported = Version {
        major: FORMAT_MAJOR,
        minor: FORMAT_MINOR,
    };
    let min_runtime = if version == (Version { major: 0, minor: 1 }) {
        // P0 files: the object schema is a subset of v1, nothing else to migrate.
        supported
    } else if version.major == FORMAT_MAJOR {
        let m = st.min_runtime.unwrap_or(supported);
        if m > supported {
            return Err(FormatError::UnsupportedVersion(m));
        }
        m
    } else {
        return Err(FormatError::UnsupportedVersion(version));
    };
    st.report.source_version = version;
    Ok((
        Document {
            min_runtime,
            objects: st.objects,
        },
        st.report,
        st.skipped,
    ))
}

fn dup(key: &str) -> FormatError {
    FormatError::Json(format!("duplicate \"{key}\""))
}

struct Root<'a>(&'a mut State);

impl<'de> Visitor<'de> for Root<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a vbie JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let st = self.0;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "format" => {
                    if st.format_ok {
                        return Err(st.fail(dup("format")));
                    }
                    if map.next_value::<String>()? != "vbie" {
                        return Err(st.fail(FormatError::WrongFormat));
                    }
                    st.format_ok = true;
                }
                "version" => {
                    if st.version.is_some() {
                        return Err(st.fail(dup("version")));
                    }
                    st.version = Some(map.next_value()?);
                }
                "minRuntime" => {
                    if st.min_runtime.is_some() {
                        return Err(st.fail(dup("minRuntime")));
                    }
                    st.min_runtime = Some(map.next_value()?);
                }
                "objects" => {
                    if st.has_objects {
                        return Err(st.fail(dup("objects")));
                    }
                    st.has_objects = true;
                    map.next_value_seed(ObjectsSeed(st))?;
                }
                _ => {
                    map.next_value::<IgnoredAny>()?;
                    st.report.unknown_properties += 1;
                }
            }
        }
        Ok(())
    }
}

struct ObjectsSeed<'a>(&'a mut State);

impl<'de> DeserializeSeed<'de> for ObjectsSeed<'_> {
    type Value = ();
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ObjectsSeed<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an array of objects")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(ObjectSeed(&mut *self.0))?.is_some() {}
        Ok(())
    }
}

struct ObjectSeed<'a>(&'a mut State);

impl<'de> DeserializeSeed<'de> for ObjectSeed<'_> {
    type Value = ();
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for ObjectSeed<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let st = self.0;
        // Counted while streaming: the vector below is never built past the limit.
        st.seen += 1;
        if st.seen > MAX_OBJECTS {
            return Err(st.fail(FormatError::TooManyObjects(st.seen)));
        }
        let mut fields: Vec<(String, &'de RawValue)> = Vec::new();
        while let Some(k) = map.next_key::<String>()? {
            fields.push((k, map.next_value()?));
        }
        match convert(&fields, st) {
            Ok(Some(o)) => st.objects.push(o),
            Ok(None) => {}
            Err(e) => return Err(st.fail(e)),
        }
        Ok(())
    }
}

fn convert(fields: &[(String, &RawValue)], st: &mut State) -> Result<Option<Object>, FormatError> {
    let raw = |name: &str| fields.iter().find(|(k, _)| k == name).map(|(_, v)| v.get());
    let bad = |id, field| FormatError::BadValue { id, field };
    if fields.iter().filter(|(k, _)| k == "type").count() > 1 {
        return Err(FormatError::DuplicateProperty {
            id: 0,
            field: "type",
        });
    }
    let type_text = raw("type").ok_or(FormatError::MissingProperty {
        id: 0,
        field: "type",
    })?;
    let type_name: String = serde_json::from_str(type_text).map_err(|_| bad(0, "type"))?;
    let Some(td) = type_by_name(&type_name) else {
        st.report.unknown_types += 1;
        st.skipped
            .extend(raw("id").and_then(|s| s.parse::<u32>().ok()));
        return Ok(None);
    };
    let id = raw("id")
        .ok_or(FormatError::MissingProperty { id: 0, field: "id" })?
        .parse::<u32>()
        .map_err(|_| bad(0, "id"))?;
    let mut properties: Vec<Property> = Vec::new();
    let mut seen: Vec<u16> = Vec::new();
    for (key, value) in fields {
        if key == "type" {
            continue;
        }
        let Some(def) = prop_by_name(key).filter(|d| d.owned_by(td.key)) else {
            st.report.unknown_properties += 1;
            continue;
        };
        if seen.contains(&def.key) {
            return Err(FormatError::DuplicateProperty {
                id,
                field: def.name,
            });
        }
        seen.push(def.key);
        if value.get() == "null" {
            continue;
        }
        properties.push(Property {
            key: def.key,
            value: parse_value(def, value.get(), id)?,
        });
    }
    Ok(Some(Object {
        type_key: td.key,
        properties,
    }))
}

fn parse_value(def: &PropDef, text: &str, id: u32) -> Result<Value, FormatError> {
    let bad = || FormatError::BadValue {
        id,
        field: def.name,
    };
    let string = || serde_json::from_str::<String>(text).map_err(|_| bad());
    let uint = || text.parse::<u32>().map_err(|_| bad());
    Ok(match def.kind {
        Kind::Uint if def.json_property_name && text.starts_with('"') => {
            let p = prop_by_name(&string()?).ok_or_else(bad)?;
            Value::Uint(u32::from(p.key))
        }
        Kind::Uint => Value::Uint(uint()?),
        Kind::Id => Value::Id(uint()?),
        Kind::Enum => {
            let name = string()?;
            let (_, v) = def
                .enum_values
                .iter()
                .find(|(n, _)| *n == name)
                .ok_or_else(bad)?;
            Value::Enum(*v)
        }
        Kind::Float => {
            let f = text.parse::<f32>().map_err(|_| bad())?;
            if !f.is_finite() {
                return Err(FormatError::InvalidNumber {
                    id,
                    field: def.name,
                });
            }
            Value::Float(f)
        }
        Kind::Color => Value::Color(parse_color(&string()?)?),
        Kind::Bool => match text {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ => return Err(bad()),
        },
        Kind::String => Value::String(string()?),
        Kind::Bytes => Value::Bytes(base64::decode(&string()?).ok_or_else(bad)?),
    })
}

/// Writes the canonical v1 text (one object per line, stored order).
pub fn write_json(doc: &Document) -> String {
    let mut out = String::from("{\n  \"format\": \"vbie\",\n");
    let _ = write!(
        out,
        "  \"version\": {{ \"major\": {FORMAT_MAJOR}, \"minor\": {FORMAT_MINOR} }},\n  \"minRuntime\": {{ \"major\": {}, \"minor\": {} }},\n  \"objects\": ",
        doc.min_runtime.major, doc.min_runtime.minor
    );
    if doc.objects.is_empty() {
        out.push_str("[]\n}\n");
        return out;
    }
    out.push_str("[\n");
    for (i, o) in doc.objects.iter().enumerate() {
        out.push_str("    { \"type\": ");
        match type_def(o.type_key) {
            Some(t) => push_str_lit(&mut out, t.name),
            None => push_str_lit(&mut out, &o.type_key.to_string()),
        }
        for p in &o.properties {
            if let Some(def) = prop_def(p.key) {
                let _ = write!(out, ", \"{}\": ", def.name);
                push_value(&mut out, def, &p.value);
            }
        }
        out.push_str(if i + 1 == doc.objects.len() {
            " }\n"
        } else {
            " },\n"
        });
    }
    out.push_str("  ]\n}\n");
    out
}

fn push_str_lit(out: &mut String, s: &str) {
    // Serializing a &str cannot fail.
    out.push_str(&serde_json::to_string(s).unwrap_or_default());
}

fn push_value(out: &mut String, def: &PropDef, v: &Value) {
    match v {
        Value::Uint(n) if def.json_property_name => match u16::try_from(*n).ok().and_then(prop_def)
        {
            Some(p) => push_str_lit(out, p.name),
            None => {
                let _ = write!(out, "{n}");
            }
        },
        Value::Uint(n) | Value::Id(n) => {
            let _ = write!(out, "{n}");
        }
        Value::Enum(n) => match def.enum_values.iter().find(|(_, e)| e == n) {
            Some((name, _)) => push_str_lit(out, name),
            None => {
                let _ = write!(out, "{n}");
            }
        },
        Value::Float(f) => {
            let _ = write!(out, "{f}");
        }
        Value::Color(c) => {
            let _ = write!(out, "\"#{c:08X}\"");
        }
        Value::Bool(b) => {
            let _ = write!(out, "{b}");
        }
        Value::String(s) => push_str_lit(out, s),
        Value::Bytes(b) => push_str_lit(out, &base64::encode(b)),
    }
}
