use vbie_format::p0::{Object, SUPPORTED, parse_json};
use vbie_format::{FormatError, Version};

const BOUNCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/bounce.vbie.json"
));

fn doc(objects: &str) -> Vec<u8> {
    format!(r#"{{"format":"vbie","version":{{"major":0,"minor":1}},"objects":[{objects}]}}"#)
        .into_bytes()
}

const BOARD: &str = r#"{"type":"Artboard","id":1,"name":"A","width":10,"height":10}"#;

fn shape(id: u32, parent: u32) -> String {
    format!(r#"{{"type":"Shape","id":{id},"parentId":{parent},"name":"S","x":0,"y":0}}"#)
}

fn count(d: &vbie_format::p0::Document, f: fn(&Object) -> bool) -> usize {
    d.objects.iter().filter(|o| f(o)).count()
}

#[test]
fn parses_bounce_fixture() {
    let d = parse_json(BOUNCE.as_bytes()).unwrap();
    assert_eq!(d.version, SUPPORTED);
    assert_eq!(count(&d, |o| matches!(o, Object::Artboard(_))), 1);
    assert_eq!(count(&d, |o| matches!(o, Object::KeyedProperty(_))), 2);
    assert_eq!(count(&d, |o| matches!(o, Object::Keyframe(_))), 4);
    // Shape defaults apply.
    let Object::Shape(s) = &d.objects[1] else {
        panic!()
    };
    assert_eq!((s.rotation, s.scale_x, s.scale_y), (0.0, 1.0, 1.0));
}

#[test]
fn rejects_wrong_format() {
    let b = br#"{"format":"lottie","version":{"major":0,"minor":1},"objects":[]}"#;
    assert_eq!(parse_json(b), Err(FormatError::WrongFormat));
}

#[test]
fn rejects_major_1() {
    let b = br#"{"format":"vbie","version":{"major":1,"minor":0},"objects":[]}"#;
    assert_eq!(
        parse_json(b),
        Err(FormatError::UnsupportedVersion(Version {
            major: 1,
            minor: 0
        }))
    );
}

#[test]
fn rejects_unknown_type() {
    let b = doc(r#"{"type":"Bone","id":7}"#);
    assert_eq!(
        parse_json(&b),
        Err(FormatError::UnsupportedType {
            id: 7,
            type_name: "Bone".into()
        })
    );
}

#[test]
fn rejects_duplicate_id() {
    let b = doc(&format!("{BOARD},{BOARD}"));
    assert_eq!(parse_json(&b), Err(FormatError::DuplicateId(1)));
}

#[test]
fn rejects_missing_parent() {
    let b = doc(&format!("{BOARD},{}", shape(2, 99)));
    assert_eq!(
        parse_json(&b),
        Err(FormatError::MissingParent {
            id: 2,
            parent_id: 99
        })
    );
}

#[test]
fn rejects_parent_cycle() {
    let b = doc(&format!("{BOARD},{},{}", shape(2, 3), shape(3, 2)));
    assert!(matches!(parse_json(&b), Err(FormatError::ParentCycle(_))));
}

#[test]
fn rejects_wrong_parent_type() {
    let b = doc(&format!(
        r#"{BOARD},{{"type":"Rect","id":2,"parentId":1,"width":1,"height":1}}"#
    ));
    assert_eq!(
        parse_json(&b),
        Err(FormatError::WrongParentType {
            id: 2,
            expected: "Shape"
        })
    );
}

#[test]
fn rejects_wrong_reference_type() {
    // Keyframe.interp must point at a CubicInterpolator.
    let b = doc(&format!(
        r#"{BOARD},{{"type":"Animation","id":2,"name":"a","duration":1,"loop":"loop"}},
        {},{{"type":"KeyedProperty","id":4,"parentId":2,"objectId":3,"property":"x"}},
        {{"type":"Keyframe","id":5,"parentId":4,"time":0,"value":0,"interp":1}}"#,
        shape(3, 1)
    ));
    assert_eq!(
        parse_json(&b),
        Err(FormatError::WrongParentType {
            id: 5,
            expected: "CubicInterpolator"
        })
    );
}

#[test]
fn rejects_bad_color() {
    let b = doc(&format!(
        r#"{BOARD},{},{{"type":"Fill","id":3,"parentId":2}},
        {{"type":"SolidColor","id":4,"parentId":3,"color":"blue"}}"#,
        shape(2, 1)
    ));
    assert!(matches!(parse_json(&b), Err(FormatError::InvalidColor(_))));
}

#[test]
fn rejects_non_finite() {
    // serde_json refuses 1e999 itself, so either error is acceptable.
    let b = doc(r#"{"type":"Artboard","id":1,"name":"A","width":1e999,"height":1}"#);
    assert!(matches!(
        parse_json(&b),
        Err(FormatError::Json(_) | FormatError::InvalidNumber { .. })
    ));
}

#[test]
fn rejects_values_that_overflow_f32() {
    // Finite as f64, but the runtime stores f32: 1e39 would become inf.
    let b = doc(&format!(
        r#"{BOARD},{{"type":"Shape","id":2,"parentId":1,"name":"S","x":1e39,"y":0}}"#
    ));
    assert_eq!(
        parse_json(&b),
        Err(FormatError::InvalidNumber { id: 2, field: "x" })
    );
}

#[test]
fn rejects_too_large() {
    let b = vec![b' '; 16 * 1024 * 1024 + 1];
    assert!(matches!(parse_json(&b), Err(FormatError::TooLarge { .. })));
}

#[test]
fn rejects_too_many_objects() {
    // The count check runs before objects are interpreted, so placeholders suffice.
    let items = vec!["0"; 100_001].join(",");
    let b = format!(r#"{{"format":"vbie","version":{{"major":0,"minor":1}},"objects":[{items}]}}"#);
    assert_eq!(
        parse_json(b.as_bytes()),
        Err(FormatError::TooManyObjects(100_001))
    );
}

#[test]
fn long_parent_chain_is_not_quadratic() {
    // 50k shapes in a row: wrong parent types, but must fail fast and not hang.
    let mut s = String::from(BOARD);
    for i in 2..50_000u32 {
        s.push(',');
        s.push_str(&shape(i, i - 1));
    }
    assert!(matches!(
        parse_json(&doc(&s)),
        Err(FormatError::WrongParentType { .. })
    ));
}

#[test]
fn garbage_never_panics() {
    let mut x: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = || {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (x >> 33) as u32
    };
    for _ in 0..1000 {
        let len = (next() % 200) as usize;
        let bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
        assert!(parse_json(&bytes).is_err());
    }
}
