//! JSON `.vbie.json` reader and writer (format v1, with P0 0.1 migration).

use std::fmt::Write;

use serde::Deserializer;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use vbie_schema::{
    FORMAT_MAJOR, FORMAT_MINOR, Kind, PropDef, prop_by_name, prop_def, props, type_by_name,
    type_def,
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
    /// First pass: read the root fields only, skip `objects` unparsed.
    header_only: bool,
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
    // The version gate runs before any object is parsed, as in the binary reader.
    let (version, min_runtime) = gate(&parse(bytes, true)?)?;
    let mut st = parse(bytes, false)?;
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

fn parse(bytes: &[u8], header_only: bool) -> Result<State, FormatError> {
    let mut st = State {
        header_only,
        ..State::default()
    };
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let res = de.deserialize_map(Root(&mut st)).and_then(|()| de.end());
    if let Err(e) = res {
        return Err(st
            .err
            .take()
            .unwrap_or_else(|| FormatError::Json(e.to_string())));
    }
    Ok(st)
}

/// Returns the source version and the effective `minRuntime`, or why the file is refused.
fn gate(st: &State) -> Result<(Version, Version), FormatError> {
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
    // ADR-0003: P0 files and a missing `minRuntime` mean 1.0, whatever this reader supports.
    let v1_0 = Version { major: 1, minor: 0 };
    let min_runtime = if version == (Version { major: 0, minor: 1 }) {
        // P0 files: the object schema is a subset of v1, nothing else to migrate.
        v1_0
    } else if version.major == FORMAT_MAJOR {
        let m = st.min_runtime.unwrap_or(v1_0);
        if m > supported {
            return Err(FormatError::UnsupportedVersion(m));
        }
        m
    } else {
        return Err(FormatError::UnsupportedVersion(version));
    };
    Ok((version, min_runtime))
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
                    if st.header_only {
                        map.next_value::<IgnoredAny>()?;
                    } else {
                        map.next_value_seed(ObjectsSeed(st))?;
                    }
                }
                // Editor-only data (ADR-0003): known, never read by runtimes.
                "editor" => {
                    map.next_value::<IgnoredAny>()?;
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
        // Unknown names are skipped unparsed; known ones are bounded by the registry,
        // since buffering stops after the first duplicate (an error).
        let mut type_raw: Option<&'de RawValue> = None;
        let mut fields: Vec<(&'static PropDef, &'de RawValue)> = Vec::new();
        let mut has_dup = false;
        let mut unknown = 0u32;
        while let Some(f) = map.next_key_seed(FieldSeed)? {
            match f {
                Field::Type if type_raw.is_some() => {
                    return Err(st.fail(FormatError::DuplicateProperty {
                        id: 0,
                        field: "type",
                    }));
                }
                Field::Type => type_raw = Some(map.next_value()?),
                // After a duplicate only the first `id` is still kept: a skipped (unknown type)
                // object seeds orphan dropping with it.
                Field::Prop(def)
                    if !has_dup
                        || (def.key == props::ID
                            && !fields.iter().any(|(d, _)| d.key == props::ID)) =>
                {
                    has_dup = fields.iter().any(|(d, _)| d.key == def.key);
                    fields.push((def, map.next_value()?));
                }
                Field::Prop(_) => {
                    map.next_value::<IgnoredAny>()?;
                }
                Field::Unknown => {
                    map.next_value::<IgnoredAny>()?;
                    unknown += 1;
                }
            }
        }
        match convert(type_raw, &fields, unknown, st) {
            Ok(Some(o)) => st.objects.push(o),
            Ok(None) => {}
            Err(e) => return Err(st.fail(e)),
        }
        Ok(())
    }
}

/// An object field name, classified without allocating.
enum Field {
    Type,
    Prop(&'static PropDef),
    Unknown,
}

struct FieldSeed;

impl<'de> DeserializeSeed<'de> for FieldSeed {
    type Value = Field;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Field, D::Error> {
        d.deserialize_str(self)
    }
}

impl Visitor<'_> for FieldSeed {
    type Value = Field;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a field name")
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Field, E> {
        Ok(match v {
            "type" => Field::Type,
            _ => prop_by_name(v).map_or(Field::Unknown, Field::Prop),
        })
    }
}

fn convert(
    type_raw: Option<&RawValue>,
    fields: &[(&'static PropDef, &RawValue)],
    unknown: u32,
    st: &mut State,
) -> Result<Option<Object>, FormatError> {
    let bad = |id, field| FormatError::BadValue { id, field };
    let type_text = type_raw
        .ok_or(FormatError::MissingProperty {
            id: 0,
            field: "type",
        })?
        .get();
    let type_name: String = serde_json::from_str(type_text).map_err(|_| bad(0, "type"))?;
    let id_raw = fields
        .iter()
        .find(|(d, _)| d.key == props::ID)
        .map(|(_, v)| v.get());
    let Some(td) = type_by_name(&type_name) else {
        st.report.unknown_types += 1;
        st.skipped
            .extend(id_raw.and_then(|s| s.parse::<u32>().ok()));
        return Ok(None);
    };
    st.report.unknown_properties += unknown;
    let id = id_raw
        .ok_or(FormatError::MissingProperty { id: 0, field: "id" })?
        .parse::<u32>()
        .map_err(|_| bad(0, "id"))?;
    let mut properties: Vec<Property> = Vec::new();
    let mut seen: Vec<u16> = Vec::new();
    let mut unknown_ref = false;
    for (def, value) in fields {
        if seen.contains(&def.key) {
            return Err(FormatError::DuplicateProperty {
                id,
                field: def.name,
            });
        }
        seen.push(def.key);
        if !def.owned_by(td.key) {
            st.report.unknown_properties += 1;
            continue;
        }
        if value.get() == "null" {
            continue;
        }
        match value_from_json(def, value.get(), id)? {
            Some(value) => properties.push(Property {
                key: def.key,
                value,
            }),
            None => unknown_ref = true,
        }
    }
    if unknown_ref {
        // Names a property this runtime does not know: drop the object and,
        // through its id, everything that hangs off it.
        st.report.dropped_objects += 1;
        st.skipped.push(id);
        return Ok(None);
    }
    Ok(Some(Object {
        type_key: td.key,
        properties,
    }))
}

/// Parses one value in `.vbie.json` syntax; `None` when a property-name value names a
/// property this runtime does not know.
pub fn value_from_json(def: &PropDef, text: &str, id: u32) -> Result<Option<Value>, FormatError> {
    let bad = || FormatError::BadValue {
        id,
        field: def.name,
    };
    let string = || serde_json::from_str::<String>(text).map_err(|_| bad());
    let uint = || text.parse::<u32>().map_err(|_| bad());
    Ok(Some(match def.kind {
        Kind::Uint if def.json_property_name && text.starts_with('"') => {
            match prop_by_name(&string()?) {
                Some(p) => Value::Uint(u32::from(p.key)),
                None => return Ok(None),
            }
        }
        Kind::Uint => Value::Uint(uint()?),
        Kind::Id => Value::Id(uint()?),
        Kind::Enum => {
            let name = string()?;
            let e = def
                .enum_values
                .iter()
                .find(|e| e.name == name)
                .ok_or_else(bad)?;
            Value::Enum(e.value)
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
    }))
}

/// Writes the canonical v1 text (one object per line, stored order) with
/// `Document::format_version` as `version` and `Document::required_runtime` as `minRuntime`.
pub fn write_json(doc: &Document) -> String {
    let (version, min_runtime) = (doc.format_version(), doc.required_runtime());
    let mut out = String::from("{\n  \"format\": \"vbie\",\n");
    let _ = write!(
        out,
        "  \"version\": {{ \"major\": {}, \"minor\": {} }},\n  \"minRuntime\": {{ \"major\": {}, \"minor\": {} }},\n  \"objects\": ",
        version.major, version.minor, min_runtime.major, min_runtime.minor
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

/// Renders one value in `.vbie.json` syntax.
pub fn value_to_json(def: &PropDef, value: &Value) -> String {
    let mut out = String::new();
    push_value(&mut out, def, value);
    out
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
        Value::Enum(n) => match def.enum_values.iter().find(|e| e.value == *n) {
            Some(e) => push_str_lit(out, e.name),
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
