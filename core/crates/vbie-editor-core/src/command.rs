//! Edit commands: JSON syntax, and `resolve`, which validates one command against the
//! document and turns names into registry keys and values into typed `Value`s.

use crate::{EditDocument, EditError};
use serde::{Deserialize, Serialize};
use vbie_format::{FormatError, Object, Property, Value, value_from_json};
use vbie_schema::{Kind, PropDef, TypeDef, prop_by_name, prop_def, props, type_by_name, type_def};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Command {
    Create {
        object: NewObject,
        #[serde(default)]
        index: Option<usize>,
    },
    Delete {
        id: u32,
    },
    Set {
        id: u32,
        key: Key,
        value: serde_json::Value,
    },
    Unset {
        id: u32,
        key: Key,
    },
    Move {
        id: u32,
        #[serde(rename = "parentId", default)]
        parent_id: Option<u32>,
        #[serde(default)]
        index: Option<usize>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewObject {
    #[serde(rename = "type")]
    pub type_name: Key,
    pub id: Option<u32>,
    pub parent_id: Option<u32>,
    #[serde(default)]
    pub props: serde_json::Map<String, serde_json::Value>,
}

/// A registry name or number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Key {
    Number(u16),
    Name(String),
}

/// Parses a JSON array of commands.
pub fn parse_commands(json: &str) -> Result<Vec<Command>, EditError> {
    serde_json::from_str(json).map_err(|e| EditError::BadCommand(e.to_string()))
}

/// A command checked against the document, in registry terms.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Resolved {
    /// `object` carries its id and parentId properties first.
    Create {
        object: Object,
        index: Option<usize>,
    },
    Delete {
        id: u32,
    },
    /// `Set` = `Some`, `Unset` = `None`.
    Put {
        id: u32,
        key: u16,
        value: Option<Value>,
    },
    Move {
        id: u32,
        parent: Option<u32>,
        index: Option<usize>,
    },
}

pub(crate) fn resolve(doc: &EditDocument, cmd: &Command) -> Result<Resolved, EditError> {
    match cmd {
        Command::Create { object, index } => {
            let td = type_of(&object.type_name)?;
            let mut properties = vec![Property {
                key: props::ID,
                value: Value::Id(object.id.unwrap_or_else(|| doc.next_id())),
            }];
            for (name, json) in &object.props {
                let def =
                    prop_by_name(name).ok_or_else(|| EditError::UnknownProperty(name.clone()))?;
                check_writable(td, def)?;
                properties.push(Property {
                    key: def.key,
                    value: parse_value(def, json)?,
                });
            }
            check_parent(doc, td, object.parent_id)?;
            if let Some(id) = object.id.filter(|id| doc.get(*id).is_some()) {
                return Err(EditError::DuplicateId(id));
            }
            if let Some(parent) = object.parent_id {
                properties.insert(
                    1,
                    Property {
                        key: props::PARENT_ID,
                        value: Value::Id(parent),
                    },
                );
            }
            Ok(Resolved::Create {
                object: Object {
                    type_key: td.key,
                    properties,
                },
                index: *index,
            })
        }
        Command::Delete { id } => {
            existing(doc, *id)?;
            Ok(Resolved::Delete { id: *id })
        }
        Command::Set { id, key, value } => {
            let (td, def) = target(doc, *id, key)?;
            check_writable(td, def)?;
            Ok(Resolved::Put {
                id: *id,
                key: def.key,
                value: Some(parse_value(def, value)?),
            })
        }
        Command::Unset { id, key } => {
            let (td, def) = target(doc, *id, key)?;
            check_writable(td, def)?;
            if def.required {
                return Err(EditError::RequiredKey(def.name));
            }
            Ok(Resolved::Put {
                id: *id,
                key: def.key,
                value: None,
            })
        }
        Command::Move {
            id,
            parent_id,
            index,
        } => {
            let td = type_for(existing(doc, *id)?)?;
            check_parent(doc, td, *parent_id)?;
            if is_in_subtree(doc, *id, *parent_id) {
                return Err(EditError::Cycle { id: *id });
            }
            Ok(Resolved::Move {
                id: *id,
                parent: *parent_id,
                index: *index,
            })
        }
    }
}

fn existing(doc: &EditDocument, id: u32) -> Result<&Object, EditError> {
    doc.get(id).ok_or(EditError::UnknownId(id))
}

fn type_for(o: &Object) -> Result<&'static TypeDef, EditError> {
    type_def(o.type_key).ok_or_else(|| EditError::UnknownType(o.type_key.to_string()))
}

fn type_of(key: &Key) -> Result<&'static TypeDef, EditError> {
    match key {
        Key::Number(n) => type_def(*n).ok_or_else(|| EditError::UnknownType(n.to_string())),
        Key::Name(s) => type_by_name(s).ok_or_else(|| EditError::UnknownType(s.clone())),
    }
}

fn prop_of(key: &Key) -> Result<&'static PropDef, EditError> {
    match key {
        Key::Number(n) => prop_def(*n).ok_or_else(|| EditError::UnknownProperty(n.to_string())),
        Key::Name(s) => prop_by_name(s).ok_or_else(|| EditError::UnknownProperty(s.clone())),
    }
}

/// Checks the id, its type and the key, in that order.
fn target(
    doc: &EditDocument,
    id: u32,
    key: &Key,
) -> Result<(&'static TypeDef, &'static PropDef), EditError> {
    let td = type_for(existing(doc, id)?)?;
    Ok((td, prop_of(key)?))
}

fn check_writable(td: &TypeDef, def: &'static PropDef) -> Result<(), EditError> {
    if def.key == props::ID || def.key == props::PARENT_ID {
        return Err(EditError::ReadOnlyKey(def.name));
    }
    if !def.owned_by(td.key) {
        return Err(EditError::NotOwned {
            type_name: td.name,
            key: def.name,
        });
    }
    Ok(())
}

fn check_parent(doc: &EditDocument, td: &TypeDef, parent: Option<u32>) -> Result<(), EditError> {
    let wrong = || EditError::WrongParent {
        type_name: td.name,
        expected: td.parents_text,
    };
    match parent {
        Some(p) => {
            let po = existing(doc, p)?;
            if td.parents.is_empty() {
                Err(EditError::NoParentAllowed(td.name))
            } else if !td.parents.contains(&po.type_key) {
                Err(wrong())
            } else {
                Ok(())
            }
        }
        None if td.parents.is_empty() => Ok(()),
        None => Err(wrong()),
    }
}

/// True when `target` is `id` or one of its descendants.
fn is_in_subtree(doc: &EditDocument, id: u32, target: Option<u32>) -> bool {
    let mut at = target;
    // The bound keeps a (never expected) cyclic document from looping forever.
    for _ in 0..=doc.document().objects.len() {
        match at {
            Some(x) if x == id => return true,
            Some(x) => at = doc.get(x).and_then(Object::parent_id),
            None => return false,
        }
    }
    true
}

fn parse_value(def: &'static PropDef, json: &serde_json::Value) -> Result<Value, EditError> {
    match value_from_json(def, &json.to_string(), 0) {
        Ok(Some(v)) => Ok(v),
        Ok(None) => Err(EditError::UnknownProperty(
            json.as_str().unwrap_or_default().to_owned(),
        )),
        Err(FormatError::InvalidNumber { .. }) => Err(EditError::NonFinite { key: def.name }),
        Err(_) => Err(EditError::WrongKind {
            key: def.name,
            expected: expected(def),
        }),
    }
}

fn expected(def: &PropDef) -> &'static str {
    match def.kind {
        Kind::Float => "number",
        Kind::Uint if def.json_property_name => "property name",
        Kind::Uint => "integer",
        Kind::Id => "object id",
        Kind::Enum => "enum name",
        Kind::Color => "color",
        Kind::String => "string",
        Kind::Bytes => "base64 string",
        Kind::Bool => "boolean",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vbie_format::{Value, from_bytes};

    fn doc(text: &str) -> EditDocument {
        EditDocument::new(from_bytes(text.as_bytes()).unwrap().0)
    }
    fn bounce() -> EditDocument {
        doc(include_str!("../../../../fixtures/bounce.vbie.json"))
    }
    fn groups() -> EditDocument {
        doc(include_str!("../../../../fixtures/groups.vbie.json"))
    }
    fn resolve_json(d: &EditDocument, json: &str) -> Result<Resolved, EditError> {
        let cmds = parse_commands(&format!("[{json}]"))?;
        resolve(d, &cmds[0])
    }

    #[test]
    fn names_and_keys_resolve_alike() {
        let d = bounce();
        let put = Resolved::Put {
            id: 3,
            key: 100,
            value: Some(Value::Float(4.0)),
        };
        assert_eq!(
            resolve_json(&d, r#"{"op":"set","id":3,"key":"cornerRadius","value":4}"#),
            Ok(put.clone())
        );
        assert_eq!(
            resolve_json(&d, r#"{"op":"set","id":3,"key":100,"value":4}"#),
            Ok(put)
        );
        let by_name = resolve_json(
            &d,
            r#"{"op":"create","object":{"type":"Shape","parentId":1,"props":{"name":"N"}}}"#,
        )
        .unwrap();
        let by_key = resolve_json(
            &d,
            r#"{"op":"create","object":{"type":100,"parentId":1,"props":{"name":"N"}}}"#,
        )
        .unwrap();
        assert_eq!(by_name, by_key);
        let Resolved::Create {
            object,
            index: None,
        } = by_name
        else {
            panic!()
        };
        assert_eq!(object.type_key, 100);
        let props: Vec<_> = object
            .properties
            .iter()
            .map(|p| (p.key, p.value.clone()))
            .collect();
        assert_eq!(
            props,
            [
                (1, Value::Id(14)),
                (2, Value::Id(1)),
                (3, Value::String("N".into()))
            ]
            .map(|(k, v)| (k, v))
        );
    }

    #[test]
    fn values_follow_the_file_syntax() {
        let d = bounce();
        let put = |json| match resolve_json(&d, json) {
            Ok(Resolved::Put { value, .. }) => value,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            put(r#"{"op":"set","id":4,"key":"fillRule","value":"evenodd"}"#),
            Some(Value::Enum(1))
        );
        assert_eq!(
            put(r##"{"op":"set","id":5,"key":"color","value":"#FF000000"}"##),
            Some(Value::Color(0xFF00_0000))
        );
        assert_eq!(
            put(r#"{"op":"set","id":8,"key":"property","value":"x"}"#),
            Some(Value::Uint(4))
        );
    }

    #[test]
    fn each_rule_has_its_error() {
        let b = bounce();
        let g = groups();
        let table: [(&EditDocument, &str, &str, Option<&str>); 22] = [
            (
                &b,
                r#"{"op":"create","object":{"type":"Blob","parentId":1}}"#,
                "unknownType",
                Some(r#"unknown type "Blob""#),
            ),
            (
                &b,
                r#"{"op":"set","id":3,"key":"cornerRadiusX","value":1}"#,
                "unknownProperty",
                Some(r#"unknown property "cornerRadiusX""#),
            ),
            (
                &b,
                r#"{"op":"set","id":2,"key":"cornerRadius","value":4}"#,
                "notOwned",
                Some(r#"Shape has no property "cornerRadius""#),
            ),
            (
                &b,
                r#"{"op":"set","id":3,"key":"width","value":"wide"}"#,
                "wrongKind",
                Some(r#"property "width" expects a number value"#),
            ),
            (
                &b,
                r#"{"op":"set","id":3,"key":"width","value":1e39}"#,
                "nonFinite",
                Some(r#"property "width" must be a finite number"#),
            ),
            (
                &b,
                r#"{"op":"set","id":4,"key":"fillRule","value":"zigzag"}"#,
                "wrongKind",
                None,
            ),
            (
                &b,
                r#"{"op":"set","id":5,"key":"color","value":"red"}"#,
                "wrongKind",
                None,
            ),
            (
                &b,
                r#"{"op":"set","id":8,"key":"property","value":"nope"}"#,
                "unknownProperty",
                None,
            ),
            (
                &b,
                r#"{"op":"create","object":{"type":"Rect","parentId":1}}"#,
                "wrongParent",
                Some("Rect must be a child of Shape"),
            ),
            (
                &b,
                r#"{"op":"create","object":{"type":"Animation","parentId":1}}"#,
                "noParentAllowed",
                Some("Animation takes no parent"),
            ),
            (
                &b,
                r#"{"op":"create","object":{"type":"Shape"}}"#,
                "wrongParent",
                Some("Shape must be a child of Artboard or Group"),
            ),
            (
                &b,
                r#"{"op":"set","id":99,"key":"x","value":1}"#,
                "unknownId",
                Some("unknown object 99"),
            ),
            (
                &b,
                r#"{"op":"create","object":{"type":"Shape","parentId":99}}"#,
                "unknownId",
                None,
            ),
            (
                &b,
                r#"{"op":"create","object":{"type":"Shape","id":2,"parentId":1}}"#,
                "duplicateId",
                Some("object id 2 already exists"),
            ),
            (
                &b,
                r#"{"op":"set","id":2,"key":"id","value":7}"#,
                "readOnlyKey",
                Some(r#"property "id" cannot be set directly"#),
            ),
            (
                &b,
                r#"{"op":"set","id":2,"key":"parentId","value":1}"#,
                "readOnlyKey",
                None,
            ),
            (
                &b,
                r#"{"op":"create","object":{"type":"Shape","parentId":1,"props":{"parentId":1}}}"#,
                "readOnlyKey",
                None,
            ),
            (
                &b,
                r#"{"op":"unset","id":3,"key":"width"}"#,
                "requiredKey",
                Some(r#"property "width" is required"#),
            ),
            (
                &g,
                r#"{"op":"move","id":2,"parentId":3}"#,
                "cycle",
                Some("object 2 cannot move into its own subtree"),
            ),
            (&b, r#"[{"op":"explode"}]"#, "badCommand", None),
            (&b, r#"{"op":"set"}"#, "badCommand", None),
            (
                &b,
                r#"{"op":"create","object":{"type":"Shape","colour":1}}"#,
                "badCommand",
                None,
            ),
        ];
        for (d, json, code, text) in table {
            let r = if json.starts_with('[') {
                parse_commands(json).map(|_| ())
            } else if json.contains(r#""op":"set"}"#) {
                parse_commands(json).map(|_| ())
            } else {
                resolve_json(d, json).map(|_| ())
            };
            let e = r.expect_err(json);
            assert_eq!(e.code(), code, "{json}");
            if let Some(t) = text {
                assert_eq!(e.to_string(), t, "{json}");
            }
        }
    }
}
