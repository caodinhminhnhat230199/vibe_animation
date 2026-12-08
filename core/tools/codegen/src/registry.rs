//! Parses and validates `spec/registry.json` into a resolved [`Registry`].

use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    format: RawFormat,
    groups: Vec<RawRange>,
    reserved: Vec<RawReserved>,
    enums: Vec<RawEnum>,
    types: Vec<RawType>,
    properties: Vec<RawProp>,
}

#[derive(Deserialize)]
struct RawFormat {
    major: u16,
    minor: u16,
}

#[derive(Deserialize)]
struct RawRange {
    name: String,
    range: [u32; 2],
}

#[derive(Deserialize)]
struct RawReserved {
    range: [u32; 2],
    #[serde(rename = "for")]
    purpose: String,
}

#[derive(Deserialize)]
struct RawEnum {
    name: String,
    values: Vec<RawEnumValue>,
}

#[derive(Deserialize)]
struct RawEnumValue {
    name: String,
    value: u32,
}

#[derive(Deserialize)]
struct RawType {
    key: u32,
    name: String,
    parents: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawOwners {
    Word(String),
    List(Vec<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProp {
    key: u32,
    name: String,
    kind: String,
    owners: RawOwners,
    #[serde(default)]
    required: bool,
    default: Option<Value>,
    #[serde(rename = "enum")]
    enum_name: Option<String>,
    targets: Option<Vec<String>>,
    #[serde(rename = "jsonAs")]
    json_as: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Uint,
    Float,
    Color,
    String,
    Bytes,
    Bool,
    Id,
    Enum,
}

impl Kind {
    fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "uint" => Kind::Uint,
            "float" => Kind::Float,
            "color" => Kind::Color,
            "string" => Kind::String,
            "bytes" => Kind::Bytes,
            "bool" => Kind::Bool,
            "id" => Kind::Id,
            "enum" => Kind::Enum,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Default {
    None,
    Uint(u32),
    Float(f32),
    Color(u32),
    String(String),
    Bool(bool),
    Enum(u32),
}

#[derive(Debug)]
pub struct EnumDef {
    pub name: String,
    pub values: Vec<(String, u32)>,
}

#[derive(Debug)]
pub struct TypeDef {
    pub key: u16,
    pub name: String,
    pub parents: Vec<String>,
}

#[derive(Debug)]
pub struct PropDef {
    pub key: u16,
    pub name: String,
    pub kind: Kind,
    /// Owner type keys, `"all"` / `"children"` already expanded.
    pub owners: Vec<u16>,
    pub required: bool,
    pub default: Default,
    pub enum_values: Vec<(String, u32)>,
    pub targets: Vec<String>,
    pub json_property_name: bool,
}

#[derive(Debug)]
pub struct Registry {
    pub major: u16,
    pub minor: u16,
    pub reserved: Vec<(u16, u16, String)>,
    pub enums: Vec<EnumDef>,
    /// Sorted by key.
    pub types: Vec<TypeDef>,
    /// Sorted by key.
    pub props: Vec<PropDef>,
}

fn is_name(s: &str, first_upper: bool) -> bool {
    let mut c = s.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() && f.is_ascii_uppercase() == first_upper)
        && c.all(|c| c.is_ascii_alphanumeric())
}

fn overlaps(a: [u32; 2], b: [u32; 2]) -> bool {
    a[0] <= b[1] && b[0] <= a[1]
}

struct Ranges<'a> {
    groups: Vec<[u32; 2]>,
    reserved: &'a [RawReserved],
}

impl Ranges<'_> {
    fn key(&self, k: u32) -> Result<u16, String> {
        let inside = |r: &[u32; 2]| (r[0]..=r[1]).contains(&k);
        if let Some(r) = self.reserved.iter().find(|r| inside(&r.range)) {
            return Err(format!("key {k} is reserved for {}", r.purpose));
        }
        if !self.groups.iter().any(inside) {
            return Err(format!("key {k} is outside every group"));
        }
        u16::try_from(k).map_err(|_| format!("key {k} does not fit u16"))
    }
}

fn parse_default(p: &RawProp, kind: Kind, values: &[(String, u32)]) -> Result<Default, String> {
    let Some(v) = p.default.as_ref().filter(|v| !v.is_null()) else {
        return Ok(Default::None);
    };
    let bad = || {
        format!(
            "property {}: default {v} does not fit kind {:?}",
            p.name, kind
        )
    };
    Ok(match kind {
        Kind::Uint => Default::Uint(
            v.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(bad)?,
        ),
        Kind::Float => {
            let f = v.as_f64().ok_or_else(bad)? as f32;
            if !f.is_finite() {
                return Err(bad());
            }
            Default::Float(f)
        }
        Kind::Color => {
            let s = v.as_str().ok_or_else(bad)?;
            let hex = s
                .strip_prefix('#')
                .filter(|h| h.len() == 8)
                .ok_or_else(bad)?;
            Default::Color(u32::from_str_radix(hex, 16).map_err(|_| bad())?)
        }
        Kind::String => Default::String(v.as_str().ok_or_else(bad)?.to_string()),
        Kind::Bool => Default::Bool(v.as_bool().ok_or_else(bad)?),
        Kind::Enum => {
            let s = v.as_str().ok_or_else(bad)?;
            let e = values.iter().find(|(n, _)| n == s);
            Default::Enum(e.ok_or_else(bad)?.1)
        }
        Kind::Bytes | Kind::Id => {
            return Err(format!(
                "property {}: {kind:?} cannot have a default",
                p.name
            ));
        }
    })
}

pub fn load(json: &str) -> Result<Registry, String> {
    let raw: Raw = serde_json::from_str(json).map_err(|e| format!("registry.json: {e}"))?;

    let mut ranges: Vec<([u32; 2], &str)> = Vec::new();
    ranges.extend(raw.groups.iter().map(|g| (g.range, g.name.as_str())));
    ranges.extend(raw.reserved.iter().map(|r| (r.range, r.purpose.as_str())));
    for (i, (a, an)) in ranges.iter().enumerate() {
        if a[0] > a[1] {
            return Err(format!("range {an}: start is after end"));
        }
        if let Some((_, bn)) = ranges[..i].iter().find(|(b, _)| overlaps(*a, *b)) {
            return Err(format!("ranges {bn} and {an} overlap"));
        }
    }
    let ranges = Ranges {
        groups: raw.groups.iter().map(|g| g.range).collect(),
        reserved: &raw.reserved,
    };

    let mut enums = Vec::new();
    for e in &raw.enums {
        if !is_name(&e.name, true) || enums.iter().any(|x: &EnumDef| x.name == e.name) {
            return Err(format!("enum {}: bad or duplicate name", e.name));
        }
        let mut values: Vec<(String, u32)> = Vec::new();
        for v in &e.values {
            if !is_name(&v.name, false) || values.iter().any(|(n, k)| *n == v.name || *k == v.value)
            {
                return Err(format!(
                    "enum {}: bad or duplicate value {}",
                    e.name, v.name
                ));
            }
            values.push((v.name.clone(), v.value));
        }
        enums.push(EnumDef {
            name: e.name.clone(),
            values,
        });
    }

    let mut types: Vec<TypeDef> = Vec::new();
    for t in &raw.types {
        let key = ranges
            .key(t.key)
            .map_err(|e| format!("type {}: {e}", t.name))?;
        if types.iter().any(|x| x.key == key) {
            return Err(format!("duplicate type key {key}"));
        }
        if !is_name(&t.name, true) || types.iter().any(|x| x.name == t.name) {
            return Err(format!("type {}: bad or duplicate name", t.name));
        }
        types.push(TypeDef {
            key,
            name: t.name.clone(),
            parents: t.parents.clone(),
        });
    }
    let type_key = |n: &str| {
        types
            .iter()
            .find(|t| t.name == n)
            .map(|t| t.key)
            .ok_or_else(|| format!("unknown type \"{n}\""))
    };
    for t in &types {
        for p in &t.parents {
            type_key(p).map_err(|e| format!("type {}: {e}", t.name))?;
        }
    }

    let mut props: Vec<PropDef> = Vec::new();
    for p in &raw.properties {
        let key = ranges
            .key(p.key)
            .map_err(|e| format!("property {}: {e}", p.name))?;
        if props.iter().any(|x| x.key == key) {
            return Err(format!("duplicate property key {key}"));
        }
        if !is_name(&p.name, false) || props.iter().any(|x| x.name == p.name) {
            return Err(format!("property {}: bad or duplicate name", p.name));
        }
        let kind = Kind::parse(&p.kind)
            .ok_or_else(|| format!("property {}: unknown kind {}", p.name, p.kind))?;
        let owners = match &p.owners {
            RawOwners::Word(w) if w == "all" && key == 1 => types.iter().map(|t| t.key).collect(),
            RawOwners::Word(w) if w == "children" && key == 2 => types
                .iter()
                .filter(|t| !t.parents.is_empty())
                .map(|t| t.key)
                .collect(),
            RawOwners::Word(w) => {
                return Err(format!(
                    "property {}: owners \"{w}\" not allowed here",
                    p.name
                ));
            }
            RawOwners::List(l) => {
                let mut ks = l
                    .iter()
                    .map(|n| type_key(n))
                    .collect::<Result<Vec<_>, _>>()?;
                ks.sort_unstable();
                ks
            }
        };
        let has_default = p.default.as_ref().is_some_and(|v| !v.is_null());
        if p.required && has_default {
            return Err(format!(
                "property {}: required and default are exclusive",
                p.name
            ));
        }
        if !p.required && !has_default && !matches!(kind, Kind::Id) {
            return Err(format!("property {}: needs required or default", p.name));
        }
        let enum_values = match (kind, &p.enum_name) {
            (Kind::Enum, Some(n)) => enums
                .iter()
                .find(|e| e.name == *n)
                .map(|e| e.values.clone())
                .ok_or_else(|| format!("property {}: unknown enum {n}", p.name))?,
            (Kind::Enum, None) => {
                return Err(format!("property {}: enum kind needs \"enum\"", p.name));
            }
            (_, Some(_)) => {
                return Err(format!("property {}: \"enum\" only for enum kind", p.name));
            }
            _ => Vec::new(),
        };
        let targets = match (&p.targets, kind) {
            (Some(t), Kind::Id) => t.clone(),
            (Some(_), _) => return Err(format!("property {}: targets only for id kind", p.name)),
            (None, _) => Vec::new(),
        };
        for t in &targets {
            type_key(t)?;
        }
        let json_property_name = match (&p.json_as, kind) {
            (None, _) => false,
            (Some(s), Kind::Uint) if s == "propertyName" => true,
            _ => {
                return Err(format!(
                    "property {}: jsonAs only \"propertyName\" on uint",
                    p.name
                ));
            }
        };
        let default = parse_default(p, kind, &enum_values)?;
        props.push(PropDef {
            key,
            name: p.name.clone(),
            kind,
            owners,
            required: p.required,
            default,
            enum_values,
            targets,
            json_property_name,
        });
    }

    types.sort_by_key(|t| t.key);
    props.sort_by_key(|p| p.key);
    Ok(Registry {
        major: raw.format.major,
        minor: raw.format.minor,
        reserved: raw
            .reserved
            .iter()
            .map(|r| (r.range[0] as u16, r.range[1] as u16, r.purpose.clone()))
            .collect(),
        enums,
        types,
        props,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const REAL: &str = include_str!("../../../../spec/registry.json");

    fn mutated(f: impl FnOnce(&mut Value)) -> Result<Registry, String> {
        let mut v: Value = serde_json::from_str(REAL).unwrap();
        f(&mut v);
        load(&v.to_string())
    }

    #[test]
    fn real_registry_is_valid() {
        let r = load(REAL).unwrap();
        assert_eq!((r.types.len(), r.props.len()), (9, 23));
    }

    #[test]
    fn rejects_duplicate_key() {
        let e = mutated(|v| v["properties"][4]["key"] = 4.into()).unwrap_err();
        assert!(e.contains("duplicate property key 4"), "{e}");
    }

    #[test]
    fn rejects_reserved_key() {
        let e = mutated(|v| v["types"][2]["key"] = 400.into()).unwrap_err();
        assert!(e.contains("key 400 is reserved for interaction"), "{e}");
    }

    #[test]
    fn rejects_key_outside_groups() {
        let e = mutated(|v| v["properties"][9]["key"] = 1000.into()).unwrap_err();
        assert!(e.contains("key 1000 is outside every group"), "{e}");
    }

    #[test]
    fn rejects_unknown_owner() {
        let e =
            mutated(|v| v["properties"][3]["owners"] = serde_json::json!(["Nope"])).unwrap_err();
        assert!(e.contains("unknown type \"Nope\""), "{e}");
    }

    #[test]
    fn rejects_required_with_default() {
        let e = mutated(|v| v["properties"][3]["required"] = true.into()).unwrap_err();
        assert!(
            e.contains("property x: required and default are exclusive"),
            "{e}"
        );
    }
}
