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
#[serde(deny_unknown_fields)]
struct RawFormat {
    major: u16,
    minor: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRange {
    name: String,
    range: [u32; 2],
    /// Runtimes older than the group's `since` may skip the entries it introduced: those
    /// never raise `minRuntime`.
    #[serde(default)]
    skippable: bool,
    since: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReserved {
    range: [u32; 2],
    #[serde(rename = "for")]
    purpose: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEnum {
    name: String,
    values: Vec<RawEnumValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEnumValue {
    name: String,
    value: u32,
    since: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawType {
    key: u32,
    name: String,
    parents: Vec<String>,
    since: Option<String>,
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
    since: Option<String>,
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

/// A format version `(major, minor)`.
pub type Since = (u16, u16);

#[derive(Debug)]
pub struct EnumDef {
    pub name: String,
    /// Name, value, since.
    pub values: Vec<(String, u32, Since)>,
}

#[derive(Debug)]
pub struct TypeDef {
    pub key: u16,
    pub name: String,
    pub parents: Vec<String>,
    pub since: Since,
    pub skippable: bool,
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
    pub enum_values: Vec<(String, u32, Since)>,
    pub targets: Vec<String>,
    pub json_property_name: bool,
    pub since: Since,
    pub skippable: bool,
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

/// Dart reserved words and built-in identifiers (`await` / `yield` included); Dart emits
/// names with a lower first letter.
const DART_RESERVED: &[&str] = &[
    "abstract",
    "as",
    "assert",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "covariant",
    "default",
    "deferred",
    "do",
    "dynamic",
    "else",
    "enum",
    "export",
    "extends",
    "extension",
    "external",
    "factory",
    "false",
    "final",
    "finally",
    "for",
    "get",
    "if",
    "implements",
    "import",
    "in",
    "interface",
    "is",
    "late",
    "library",
    "mixin",
    "new",
    "null",
    "operator",
    "part",
    "required",
    "rethrow",
    "return",
    "set",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typedef",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

/// Rust keywords (strict and reserved). Rust emits `SCREAMING_CASE` constants and
/// `UpperFirst` enum names and variants, so only `Self` can actually collide.
/// TypeScript emits names as object keys, where reserved words are legal.
const RUST_RESERVED: &[&str] = &[
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

fn check_reserved(name: &str) -> Result<(), String> {
    let mut c = name.chars();
    let (lower, upper) = match c.next() {
        Some(f) => (
            f.to_ascii_lowercase().to_string() + c.as_str(),
            f.to_ascii_uppercase().to_string() + c.as_str(),
        ),
        None => return Ok(()),
    };
    if DART_RESERVED.contains(&lower.as_str()) {
        return Err(format!(
            "name \"{name}\" is a reserved word in Dart (`{lower}`)"
        ));
    }
    if RUST_RESERVED.contains(&upper.as_str()) {
        return Err(format!(
            "name \"{name}\" is a reserved word in Rust (`{upper}`)"
        ));
    }
    Ok(())
}

/// Names the emitters already generate (`<Table>Since`, `TypeKey`, ...); a registry name
/// equal to one would redefine it in TS or Dart.
fn check_generated_clash(name: &str) -> Result<(), String> {
    const GENERATED: &[&str] = &[
        "TypeKey",
        "PropertyKey",
        "FormatVersion",
        "Kind",
        "DefaultValue",
        "TypeDef",
        "EnumValue",
        "PropDef",
    ];
    if name.ends_with("Since") || GENERATED.contains(&name) {
        return Err(format!("name \"{name}\" clashes with a generated name"));
    }
    Ok(())
}

fn overlaps(a: [u32; 2], b: [u32; 2]) -> bool {
    a[0] <= b[1] && b[0] <= a[1]
}

struct Ranges<'a> {
    /// Each group with its parsed `since`.
    groups: Vec<(&'a RawRange, Since)>,
    reserved: &'a [RawReserved],
}

impl Ranges<'_> {
    /// The key and whether it is skippable: in a skippable group and introduced with it.
    /// An entry older than its group is an error.
    fn key(&self, k: u32, since: Since) -> Result<(u16, bool), String> {
        let inside = |r: &[u32; 2]| (r[0]..=r[1]).contains(&k);
        if let Some(r) = self.reserved.iter().find(|r| inside(&r.range)) {
            return Err(format!("key {k} is reserved for {}", r.purpose));
        }
        let Some((g, g_since)) = self.groups.iter().find(|(g, _)| inside(&g.range)) else {
            return Err(format!("key {k} is outside every group"));
        };
        if since < *g_since {
            return Err(format!(
                "since {}.{} is older than its group {} ({}.{})",
                since.0, since.1, g.name, g_since.0, g_since.1
            ));
        }
        let key = u16::try_from(k).map_err(|_| format!("key {k} does not fit u16"))?;
        Ok((key, g.skippable && since == *g_since))
    }
}

/// `"major.minor"`, default 1.0, from 1.0 up to the format version.
fn parse_since(s: Option<&str>, format: Since, what: &str) -> Result<Since, String> {
    let Some(s) = s else { return Ok((1, 0)) };
    let num = |p: &str| {
        p.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| p.parse::<u16>().ok())
            .flatten()
    };
    let v = s
        .split_once('.')
        .and_then(|(a, b)| Some((num(a)?, num(b)?)))
        .ok_or_else(|| format!("{what}: since \"{s}\" must be \"major.minor\""))?;
    if v.0 != format.0 || v > format {
        return Err(format!(
            "{what}: since \"{s}\" must be between {}.0 and the format version {}.{}",
            format.0, format.0, format.1
        ));
    }
    Ok(v)
}

fn parse_default(
    p: &RawProp,
    kind: Kind,
    values: &[(String, u32, Since)],
) -> Result<Default, String> {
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
            let e = values.iter().find(|(n, _, _)| n == s);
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
    let format = (raw.format.major, raw.format.minor);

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
    let mut groups = Vec::new();
    for g in &raw.groups {
        let what = format!("group {}", g.name);
        groups.push((g, parse_since(g.since.as_deref(), format, &what)?));
    }
    let ranges = Ranges {
        groups,
        reserved: &raw.reserved,
    };

    let mut enums = Vec::new();
    for e in &raw.enums {
        if !is_name(&e.name, true) || enums.iter().any(|x: &EnumDef| x.name == e.name) {
            return Err(format!("enum {}: bad or duplicate name", e.name));
        }
        check_reserved(&e.name).map_err(|m| format!("enum {}: {m}", e.name))?;
        check_generated_clash(&e.name).map_err(|m| format!("enum {}: {m}", e.name))?;
        let mut values: Vec<(String, u32, Since)> = Vec::new();
        for v in &e.values {
            if !is_name(&v.name, false)
                || values.iter().any(|(n, k, _)| *n == v.name || *k == v.value)
            {
                return Err(format!(
                    "enum {}: bad or duplicate value {}",
                    e.name, v.name
                ));
            }
            check_reserved(&v.name).map_err(|m| format!("enum {}: {m}", e.name))?;
            let what = format!("enum {} value {}", e.name, v.name);
            values.push((
                v.name.clone(),
                v.value,
                parse_since(v.since.as_deref(), format, &what)?,
            ));
        }
        enums.push(EnumDef {
            name: e.name.clone(),
            values,
        });
    }

    let mut types: Vec<TypeDef> = Vec::new();
    for t in &raw.types {
        let since = parse_since(t.since.as_deref(), format, &format!("type {}", t.name))?;
        let (key, skippable) = ranges
            .key(t.key, since)
            .map_err(|e| format!("type {}: {e}", t.name))?;
        if types.iter().any(|x| x.key == key) {
            return Err(format!("duplicate type key {key}"));
        }
        if !is_name(&t.name, true) || types.iter().any(|x| x.name == t.name) {
            return Err(format!("type {}: bad or duplicate name", t.name));
        }
        check_reserved(&t.name).map_err(|m| format!("type {}: {m}", t.name))?;
        check_generated_clash(&t.name).map_err(|m| format!("type {}: {m}", t.name))?;
        types.push(TypeDef {
            key,
            name: t.name.clone(),
            parents: t.parents.clone(),
            since,
            skippable,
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
        let since = parse_since(p.since.as_deref(), format, &format!("property {}", p.name))?;
        let (key, skippable) = ranges
            .key(p.key, since)
            .map_err(|e| format!("property {}: {e}", p.name))?;
        if props.iter().any(|x| x.key == key) {
            return Err(format!("duplicate property key {key}"));
        }
        if !is_name(&p.name, false) || props.iter().any(|x| x.name == p.name) {
            return Err(format!("property {}: bad or duplicate name", p.name));
        }
        check_reserved(&p.name).map_err(|m| format!("property {}: {m}", p.name))?;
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
            since,
            skippable,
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
        assert_eq!((r.types.len(), r.props.len(), r.enums.len()), (83, 171, 28));
    }

    #[test]
    fn rejects_generated_name_clash() {
        for name in ["TypeKeySince", "PropertyKey"] {
            let e = mutated(|v| v["enums"][0]["name"] = name.into()).unwrap_err();
            assert!(
                e.contains(&format!("name \"{name}\" clashes with a generated name")),
                "{e}"
            );
        }
        let e = mutated(|v| v["types"][2]["name"] = "FillRuleSince".into()).unwrap_err();
        assert!(e.contains("type FillRuleSince:"), "{e}");
    }

    #[test]
    fn rejects_duplicate_key() {
        let e = mutated(|v| v["properties"][4]["key"] = 4.into()).unwrap_err();
        assert!(e.contains("duplicate property key 4"), "{e}");
    }

    #[test]
    fn rejects_reserved_key() {
        let e = mutated(|v| v["types"][2]["key"] = 1100.into()).unwrap_err();
        assert!(e.contains("key 1100 is reserved for future"), "{e}");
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

    #[test]
    fn rejects_reserved_word() {
        let e = mutated(|v| v["properties"][3]["name"] = "in".into()).unwrap_err();
        assert!(e.contains("\"in\" is a reserved word in Dart"), "{e}");
        let e = mutated(|v| v["enums"][0]["name"] = "Self".into()).unwrap_err();
        assert!(e.contains("\"Self\" is a reserved word in Rust"), "{e}");
        // `loop` is a Rust keyword, but Rust emits it as `LOOP` / `Loop`: allowed.
        assert!(load(REAL).is_ok());
    }

    #[test]
    fn rejects_unknown_fields() {
        for path in [
            &["format"][..],
            &["groups", "0"],
            &["reserved", "0"],
            &["enums", "0"],
            &["enums", "0", "values", "0"],
            &["types", "0"],
        ] {
            let e = mutated(|v| {
                let mut node = v;
                for k in path {
                    node = match k.parse::<usize>() {
                        Ok(i) => &mut node[i],
                        Err(_) => &mut node[*k],
                    };
                }
                node["parnets"] = serde_json::json!([]);
            })
            .unwrap_err();
            assert!(e.contains("unknown field `parnets`"), "{path:?}: {e}");
        }
    }

    #[test]
    fn since_defaults_and_is_validated() {
        let r = load(REAL).unwrap();
        let by_key = |k: u16| {
            if k < 400 {
                (1, 0)
            } else if (423..500).contains(&k) {
                (1, 7)
            } else if k < 500 {
                (1, 1)
            } else if k < 600 {
                (1, 2)
            } else if k >= 900 {
                (1, 6)
            } else if (700..900).contains(&k) {
                (1, 8)
            } else if k >= 610 {
                (1, 7)
            } else if k >= 604 {
                (1, 4)
            } else {
                (1, 3)
            }
        };
        let prop_since = |k: u16| {
            if matches!(k, 508 | 509) {
                (1, 11)
            } else if (814..=818).contains(&k) {
                (1, 10)
            } else if matches!(k, 319 | 419 | 812 | 813) {
                (1, 9)
            } else if k >= 903 {
                (1, 6)
            } else if k >= 900 {
                (1, 5)
            } else if (700..900).contains(&k) {
                (1, 8)
            } else if (622..900).contains(&k) || (412..419).contains(&k) {
                (1, 7)
            } else if k >= 609 {
                (1, 4)
            } else if k >= 600 {
                (1, 3)
            } else if k >= 500 {
                (1, 2)
            } else if k >= 400 || k == 115 || k == 116 {
                (1, 1)
            } else {
                (1, 0)
            }
        };
        assert!(r.types.iter().all(|t| t.since == by_key(t.key)));
        assert!(r.props.iter().all(|p| p.since == prop_since(p.key)));
        let v1_1_enums = [
            "ConditionOp",
            "ListenerEvent",
            "StateEventWhen",
            "BoolChange",
            "MaskMode",
        ];
        let v1_2_enums = ["TextAlign", "TextWrap", "TextOverflow"];
        for e in &r.enums {
            let since = if matches!(
                e.name.as_str(),
                "ViewModelKind"
                    | "BindingDir"
                    | "LayoutDirection"
                    | "LayoutAlign"
                    | "LayoutAlignSelf"
                    | "LayoutJustify"
                    | "LayoutSizingMode"
            ) {
                (1, 8)
            } else if e.name == "LayerBlendMode" || e.name == "KeyEventKind" {
                (1, 7)
            } else if e.name == "EffectMode" {
                (1, 5)
            } else if e.name == "DistanceMode" {
                (1, 4)
            } else if v1_2_enums.contains(&e.name.as_str()) {
                (1, 2)
            } else if v1_1_enums.contains(&e.name.as_str()) {
                (1, 1)
            } else {
                (1, 0)
            };
            assert!(e.values.iter().all(|v| v.2 == since), "{}", e.name);
        }
        let r = mutated(|v| v["types"][0]["since"] = "1.0".into()).unwrap();
        assert_eq!(r.types[0].since, (1, 0));
        for (path, what) in [
            (&["types", "0"][..], "type Artboard"),
            (&["properties", "3"], "property x"),
            (&["enums", "0", "values", "1"], "enum LoopMode value loop"),
        ] {
            for (bad, msg) in [
                ("1.12", "must be between 1.0 and the format version 1.11"),
                ("0.9", "must be between 1.0 and the format version 1.11"),
                ("1", "must be \"major.minor\""),
                ("1.+0", "must be \"major.minor\""),
            ] {
                let e = mutated(|v| {
                    let mut node = v;
                    for k in path {
                        node = match k.parse::<usize>() {
                            Ok(i) => &mut node[i],
                            Err(_) => &mut node[*k],
                        };
                    }
                    node["since"] = bad.into();
                })
                .unwrap_err();
                assert!(e.contains(what) && e.contains(msg), "{bad}: {e}");
            }
        }
    }

    #[test]
    fn interaction_group_is_skippable() {
        let r = load(REAL).unwrap();
        let ty = |n: &str| r.types.iter().find(|t| t.name == n).unwrap().skippable;
        let prop = |n: &str| r.props.iter().find(|p| p.name == n).unwrap().skippable;
        assert!(ty("StateMachine") && ty("EventKey"));
        assert!(prop("targetId") && prop("boolChange"));
        assert!(!ty("Shape") && !prop("name") && !prop("value"));
        // Entries added to the group after 1.1 are not skippable.
        let r = mutated(|v| {
            v["types"][29]["since"] = "1.7".into();
            let listener_event = v["enums"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|entry| entry["name"] == "ListenerEvent")
                .unwrap();
            listener_event["values"][4]["since"] = "1.7".into();
        })
        .unwrap();
        let sm = r.types.iter().find(|t| t.name == "StateMachine").unwrap();
        assert_eq!((sm.since, sm.skippable), ((1, 7), false));
        let pe = r.props.iter().find(|p| p.name == "pointerEvent").unwrap();
        assert!(pe.skippable && pe.enum_values[4] == ("move".into(), 4, (1, 7)));
        // An entry older than its group is refused.
        let e = mutated(|v| v["types"][29]["since"] = "1.0".into()).unwrap_err();
        assert!(
            e.contains("type StateMachine: since 1.0 is older than its group interaction (1.1)"),
            "{e}"
        );
    }
}
