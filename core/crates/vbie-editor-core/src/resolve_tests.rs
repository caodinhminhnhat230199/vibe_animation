use super::*;
use crate::command::parse_commands;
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
    let table: [(&EditDocument, &str, &str, Option<&str>); 24] = [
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
            Some("Shape must be a child of Artboard or Group or Bone"),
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
        (&b, r#"{"op":"explode"}"#, "badCommand", None),
        (&b, r#"{"op":"set"}"#, "badCommand", None),
        (
            &b,
            r#"{"op":"move","id":2,"parentid":1}"#,
            "badCommand",
            None,
        ),
        (&b, r#"{"op":"delete","id":2,"idx":1}"#, "badCommand", None),
        (
            &b,
            r#"{"op":"create","object":{"type":"Shape","colour":1}}"#,
            "badCommand",
            None,
        ),
    ];
    for (d, json, code, text) in table {
        let e = resolve_json(d, json).expect_err(json);
        assert_eq!(e.code(), code, "{json}");
        if let Some(t) = text {
            assert_eq!(e.to_string(), t, "{json}");
        }
    }
}

#[test]
fn commands_must_be_an_array() {
    assert_eq!(
        parse_commands(r#"{"op":"delete","id":2}"#)
            .unwrap_err()
            .code(),
        "badCommand"
    );
}

#[test]
fn omitted_id_cannot_collide_at_u32_max() {
    let text = include_str!("../../../../fixtures/bounce.vbie.json")
        .replace(r#""id": 13,"#, r#""id": 4294967295,"#);
    let d = doc(&text);
    let cmd = r#"{"op":"create","object":{"type":"Shape","parentId":1}}"#;
    assert_eq!(resolve_json(&d, cmd), Err(EditError::DuplicateId(u32::MAX)));
}
