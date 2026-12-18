#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use vbie_format::{Document, LoadReport, Object, Property, Value, Version};
use vbie_format::{
    FormatError, from_bytes, read_binary, read_json, validate, value_from_json, value_to_json,
    write_binary,
};
use vbie_schema::{prop_by_name, props, types};

const LEGACY: &str = include_str!("../../../../fixtures/legacy/bounce-0.1.vbie.json");
const BOARD: &str = r#"{"type":"Artboard","id":1,"width":10,"height":10}"#;

fn doc(objects: &str) -> Vec<u8> {
    format!(r#"{{"format":"vbie","version":{{"major":1,"minor":0}},"objects":[{objects}]}}"#)
        .into_bytes()
}

fn shape(id: u32, parent: u32) -> String {
    format!(r#"{{"type":"Shape","id":{id},"parentId":{parent}}}"#)
}

fn err(objects: &str) -> FormatError {
    read_json(&doc(objects)).unwrap_err()
}

fn ok(objects: &str) -> (Document, vbie_format::LoadReport) {
    read_json(&doc(objects)).unwrap()
}

#[test]
fn parses_bounce_fixture() {
    let (d, _) = from_bytes(LEGACY.as_bytes()).unwrap();
    let n = |t| d.objects.iter().filter(|o| o.type_key == t).count();
    assert_eq!(n(types::ARTBOARD), 1);
    assert_eq!(n(types::KEYED_PROPERTY), 2);
    assert_eq!(n(types::KEYFRAME), 4);
}

#[test]
fn rejects_duplicate_id() {
    assert_eq!(
        err(&format!("{BOARD},{BOARD}")),
        FormatError::DuplicateId(1)
    );
}

#[test]
fn rejects_missing_parent() {
    assert_eq!(
        err(&format!("{BOARD},{}", shape(2, 99))),
        FormatError::MissingParent {
            id: 2,
            parent_id: 99
        }
    );
}

#[test]
fn rejects_parent_cycle() {
    let e = err(&format!("{BOARD},{},{}", shape(2, 3), shape(3, 2)));
    assert!(matches!(e, FormatError::ParentCycle(_)));
}

#[test]
fn rejects_wrong_parent_type() {
    let r = r#"{"type":"Rect","id":2,"parentId":1,"width":1,"height":1}"#;
    assert_eq!(
        err(&format!("{BOARD},{r}")),
        FormatError::WrongParentType {
            id: 2,
            expected: "Shape"
        }
    );
}

const ANIM: &str = r#"{"type":"Animation","id":2,"duration":1}"#;
const KP: &str = r#"{"type":"KeyedProperty","id":4,"parentId":2,"objectId":3,"property":"x"}"#;

#[test]
fn rejects_wrong_reference_type() {
    let kf = r#"{"type":"Keyframe","id":5,"parentId":4,"time":0,"value":0,"interp":1}"#;
    assert_eq!(
        err(&format!("{BOARD},{ANIM},{},{KP},{kf}", shape(3, 1))),
        FormatError::WrongParentType {
            id: 5,
            expected: "CubicInterpolator or HoldInterpolator or ElasticInterpolator or SpringInterpolator"
        }
    );
}

#[test]
fn long_parent_chain_is_not_quadratic() {
    let mut s = String::from(BOARD);
    for i in 2..=50_000 {
        s.push(',');
        s.push_str(&shape(i, i - 1));
    }
    assert!(matches!(err(&s), FormatError::WrongParentType { .. }));
}

#[test]
fn rejects_missing_required() {
    let r = r#"{"type":"Rect","id":3,"parentId":2,"height":1}"#;
    assert_eq!(
        err(&format!("{BOARD},{},{r}", shape(2, 1))),
        FormatError::MissingProperty {
            id: 3,
            field: "width"
        }
    );
    assert_eq!(
        err(&format!(r#"{BOARD},{{"type":"Shape","id":2}}"#)),
        FormatError::MissingProperty {
            id: 2,
            field: "parentId"
        }
    );
    assert_eq!(
        err(r#"{"type":"Artboard","width":1,"height":1}"#),
        FormatError::MissingProperty { id: 0, field: "id" }
    );
}

#[test]
fn drops_children_of_unknown_type() {
    let (d, r) = ok(&format!(
        r##"{BOARD},{{"type":"Ellipse2","id":2,"parentId":1}},{{"type":"Fill","id":3,"parentId":2}},{{"type":"SolidColor","id":4,"parentId":3,"color":"#FF0000FF"}}"##
    ));
    assert_eq!(d.objects.len(), 1);
    assert_eq!(d.objects[0].type_key, types::ARTBOARD);
    assert_eq!((r.unknown_types, r.dropped_objects), (1, 2));
}

fn kf(id: u32, parent: u32, extra: &str) -> String {
    format!(r#"{{"type":"Keyframe","id":{id},"parentId":{parent},"time":0,"value":0{extra}}}"#)
}

#[test]
fn drops_holder_of_required_reference() {
    let (d, r) = ok(&format!(
        r#"{BOARD},{ANIM},{{"type":"Gone","id":3}},{KP},{},{}"#,
        kf(5, 4, ""),
        kf(6, 4, "")
    ));
    assert_eq!(d.objects.len(), 2);
    assert_eq!(r.dropped_objects, 3);
}

#[test]
fn clears_optional_reference_to_dropped() {
    let (d, r) = ok(&format!(
        r#"{BOARD},{ANIM},{},{KP},{{"type":"Gone","id":9}},{}"#,
        shape(3, 1),
        kf(5, 4, r#","interp":9"#)
    ));
    let k = d
        .objects
        .iter()
        .find(|o| o.type_key == types::KEYFRAME)
        .unwrap();
    assert_eq!(k.reference(props::INTERP), None);
    assert_eq!(r.dropped_objects, 0);
}

#[test]
fn orphan_chain_is_linear() {
    let mut s = String::from(r#"{"type":"Gone","id":1}"#);
    for i in 2..=50_000 {
        s.push(',');
        s.push_str(&shape(i, i - 1));
    }
    let (d, r) = ok(&s);
    assert!(d.objects.is_empty());
    assert_eq!(r.dropped_objects, 49_999);
}

#[test]
fn binary_is_checked_too() {
    let obj = |t, ps: &[(u16, u32)]| Object {
        type_key: t,
        properties: ps
            .iter()
            .map(|&(key, v)| Property {
                key,
                value: Value::Id(v),
            })
            .collect(),
    };
    let d = Document {
        min_runtime: Version { major: 1, minor: 0 },
        objects: vec![obj(types::SHAPE, &[(props::ID, 2), (props::PARENT_ID, 99)])],
    };
    assert_eq!(
        read_binary(&write_binary(&d)).unwrap_err(),
        FormatError::MissingParent {
            id: 2,
            parent_id: 99
        }
    );
}

#[test]
fn skipped_id_colliding_with_live_object_drops_nothing() {
    let rect = r#"{"type":"Rect","id":3,"parentId":2,"width":1,"height":1}"#;
    let (d, r) = ok(&format!(
        r#"{{"type":"Gone","id":2}},{BOARD},{},{rect}"#,
        shape(2, 1)
    ));
    assert_eq!(d.objects.len(), 3);
    assert_eq!(r.dropped_objects, 0);
}

#[test]
fn binary_drops_children_of_unknown_type() {
    // Same shape as `drops_children_of_unknown_type`, through the binary reader:
    // Artboard 1 <- unknown type 900 (id 2) <- Fill 3 <- SolidColor 4.
    let obj = |t, ps: Vec<(u16, Value)>| Object {
        type_key: t,
        properties: ps
            .into_iter()
            .map(|(key, value)| Property { key, value })
            .collect(),
    };
    let d = Document {
        min_runtime: Version { major: 1, minor: 0 },
        objects: vec![
            obj(
                types::ARTBOARD,
                vec![
                    (props::ID, Value::Id(1)),
                    (props::WIDTH, Value::Float(10.0)),
                    (props::HEIGHT, Value::Float(10.0)),
                ],
            ),
            obj(
                999,
                vec![(props::ID, Value::Id(2)), (props::PARENT_ID, Value::Id(1))],
            ),
            obj(
                types::FILL,
                vec![(props::ID, Value::Id(3)), (props::PARENT_ID, Value::Id(2))],
            ),
            obj(
                types::SOLID_COLOR,
                vec![
                    (props::ID, Value::Id(4)),
                    (props::PARENT_ID, Value::Id(3)),
                    (props::COLOR, Value::Color(0xff00_00ff)),
                ],
            ),
        ],
    };
    let (d, r) = read_binary(&write_binary(&d)).unwrap();
    assert_eq!(d.objects.len(), 1);
    assert_eq!(d.objects[0].type_key, types::ARTBOARD);
    assert_eq!((r.unknown_types, r.dropped_objects), (1, 2));
}

fn bounce_doc() -> Document {
    from_bytes(include_bytes!("../../../../fixtures/bounce.vbie.json"))
        .unwrap()
        .0
}

fn obj(type_key: u16, id: u32) -> Object {
    Object {
        type_key,
        properties: vec![Property {
            key: props::ID,
            value: Value::Id(id),
        }],
    }
}

#[test]
fn validate_checks_count_finiteness_and_structure() {
    let mut d = bounce_doc();
    assert_eq!(validate(&mut d), Ok(LoadReport::default()));

    let mut d = bounce_doc();
    d.objects
        .iter_mut()
        .find(|o| o.id() == 3)
        .unwrap()
        .properties
        .retain(|p| p.key != props::WIDTH);
    assert_eq!(
        validate(&mut d),
        Err(FormatError::MissingProperty {
            id: 3,
            field: "width"
        })
    );

    let mut d = bounce_doc();
    let shape = d.objects.iter_mut().find(|o| o.id() == 2).unwrap();
    shape.properties.retain(|p| p.key != props::X);
    shape.properties.push(Property {
        key: props::X,
        value: Value::Float(f32::NAN),
    });
    assert_eq!(
        validate(&mut d),
        Err(FormatError::InvalidNumber { id: 2, field: "x" })
    );

    let mut d = Document {
        min_runtime: Version::default(),
        objects: (1..=100_001).map(|i| obj(types::SHAPE, i)).collect(),
    };
    assert_eq!(validate(&mut d), Err(FormatError::TooManyObjects(100_001)));
}

#[test]
fn value_json_helpers_match_the_file_syntax() {
    let def = |n| prop_by_name(n).unwrap();
    let from = |n, j| value_from_json(def(n), j, 1);
    assert_eq!(from("fillRule", "\"evenodd\""), Ok(Some(Value::Enum(1))));
    assert_eq!(
        value_to_json(def("fillRule"), &Value::Enum(1)),
        "\"evenodd\""
    );
    assert_eq!(from("property", "\"x\""), Ok(Some(Value::Uint(4))));
    assert_eq!(from("property", "\"nope\""), Ok(None));
    assert_eq!(
        from("color", "\"#FF112233\""),
        Ok(Some(Value::Color(0xFF11_2233)))
    );
    assert_eq!(
        value_to_json(def("color"), &Value::Color(0xFF11_2233)),
        "\"#FF112233\""
    );
    assert_eq!(
        from("x", "1e39"),
        Err(FormatError::InvalidNumber { id: 1, field: "x" })
    );
}

#[test]
fn interaction_objects_validate() {
    let sm = r#"{"type":"StateMachine","id":10,"name":"SM"},{"type":"StateMachineLayer","id":11,"parentId":10},{"type":"EntryState","id":12,"parentId":11},{"type":"AnimationState","id":13,"parentId":11,"animationId":2}"#;
    let to = |target: u32| {
        format!(
            r#"{{"type":"StateTransition","id":14,"parentId":12,"targetId":{target},"duration":0}}"#
        )
    };
    let fill = r#"{"type":"Fill","id":4,"parentId":3}"#;
    let base = format!("{BOARD},{ANIM},{},{fill},{sm}", shape(3, 1));
    let (mut d, _) = ok(&format!("{base},{}", to(13)));
    assert_eq!(validate(&mut d), Ok(LoadReport::default()));
    assert_eq!(
        err(&format!("{base},{}", to(4))),
        FormatError::WrongParentType {
            id: 14,
            expected: "AnimationState or BlendState1D or BlendState2D or ExitState or Shape or Group or Image or Text"
        }
    );
}
