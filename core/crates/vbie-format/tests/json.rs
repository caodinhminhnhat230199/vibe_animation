use vbie_format::{
    Document, FormatError, MAX_BYTES, Object, Property, Value, Version, from_bytes, read_binary,
    read_json, write_binary, write_json,
};
use vbie_schema::{props, types};

const LEGACY: &str = include_str!("../../../../fixtures/legacy/bounce-0.1.vbie.json");

fn v(major: u16, minor: u16) -> Version {
    Version { major, minor }
}

fn obj(type_key: u16, ps: &[(u16, Value)]) -> Object {
    Object {
        type_key,
        properties: ps
            .iter()
            .map(|(key, value)| Property {
                key: *key,
                value: value.clone(),
            })
            .collect(),
    }
}

fn artboard() -> Object {
    obj(
        types::ARTBOARD,
        &[
            (props::ID, Value::Id(1)),
            (props::WIDTH, Value::Float(200.0)),
            (props::HEIGHT, Value::Float(100.0)),
        ],
    )
}

fn doc(objects: Vec<Object>) -> Document {
    Document {
        min_runtime: v(1, 0),
        objects,
    }
}

const ART: &str = r#"{"type":"Artboard","id":1,"width":10,"height":10}"#;
const SHAPE: &str = r#"{"type":"Shape","id":2,"parentId":1"#;

fn wrap(version: &str, extra: &str, objects: &str) -> String {
    format!(r#"{{"format":"vbie","version":{version},{extra}"objects":[{objects}]}}"#)
}

fn load(objects: &str) -> Result<(Document, vbie_format::LoadReport), FormatError> {
    read_json(wrap(r#"{"major":1,"minor":0}"#, "", objects).as_bytes())
}

fn shape_with(field: &str) -> String {
    format!("{ART},{SHAPE},{field}}}")
}

#[test]
fn writes_exact_text_minimal() {
    assert_eq!(
        write_json(&doc(vec![artboard()])),
        "{\n  \"format\": \"vbie\",\n  \"version\": { \"major\": 1, \"minor\": 0 },\n  \"minRuntime\": { \"major\": 1, \"minor\": 0 },\n  \"objects\": [\n    { \"type\": \"Artboard\", \"id\": 1, \"width\": 200, \"height\": 100 }\n  ]\n}\n"
    );
    assert!(write_json(&doc(vec![])).contains("\"objects\": []\n}\n"));
}

#[test]
fn migrates_p0_bounce() {
    let (d, r) = read_json(LEGACY.as_bytes()).unwrap();
    assert_eq!(r.source_version, v(0, 1));
    assert_eq!(d.min_runtime, v(1, 0));
    assert_eq!(d.objects.len(), 13);
    assert_eq!(d.objects[1].float(props::SCALE_X), 1.0);
    assert_eq!(d.objects[4].color(props::COLOR), 0xff3b5bdb);
    assert_eq!(d.objects[7].uint(props::PROPERTY), u32::from(props::Y));
}

#[test]
fn bounce_round_trips_both_ways() {
    let (d, _) = read_json(LEGACY.as_bytes()).unwrap();
    assert_eq!(read_binary(&write_binary(&d)).unwrap().0, d);
    let (j, _) = read_json(write_json(&d).as_bytes()).unwrap();
    assert_eq!(j, d);
    assert_eq!(write_binary(&j), write_binary(&d));
}

#[test]
fn version_rules() {
    let rd = |ver: &str, extra: &str| read_json(wrap(ver, extra, ART).as_bytes());
    for ver in [r#"{"major":0,"minor":2}"#, r#"{"major":2,"minor":0}"#] {
        assert!(
            matches!(rd(ver, ""), Err(FormatError::UnsupportedVersion(_))),
            "{ver}"
        );
    }
    assert!(rd(r#"{"major":1,"minor":4}"#, "").is_ok());
    // No minRuntime means 1.0, whatever the file or reader version; 1.1..=1.5 are accepted.
    let min = |ver: &str, extra: &str| rd(ver, extra).unwrap().0.min_runtime;
    assert_eq!(min(r#"{"major":1,"minor":1}"#, ""), v(1, 0));
    assert_eq!(
        min(
            r#"{"major":1,"minor":1}"#,
            r#""minRuntime":{"major":1,"minor":1},"#
        ),
        v(1, 1)
    );
    assert_eq!(
        rd(
            r#"{"major":1,"minor":0}"#,
            r#""minRuntime":{"major":1,"minor":11},"#
        )
        .unwrap_err(),
        FormatError::UnsupportedVersion(v(1, 11))
    );
    let lottie = r#"{"format":"lottie","version":{"major":1,"minor":0},"objects":[]}"#;
    assert_eq!(
        read_json(lottie.as_bytes()).unwrap_err(),
        FormatError::WrongFormat
    );
}

#[test]
fn skips_unknown_type_field_and_root_field() {
    let text = wrap(
        r#"{"major":1,"minor":0}"#,
        r#""zzRoot":{},"#,
        r#"{"type":"Artboard","id":1,"width":10,"height":10,"zz":1},{"type":"FutureGizmo","id":7}"#,
    );
    let (d, r) = read_json(text.as_bytes()).unwrap();
    assert_eq!(d.objects.len(), 1);
    assert_eq!((r.unknown_types, r.unknown_properties), (1, 2));
}

#[test]
fn root_editor_block_is_known_and_ignored() {
    let text = wrap(r#"{"major":1,"minor":0}"#, r#""editor":{"a":[1]},"#, ART);
    let (d, r) = read_json(text.as_bytes()).unwrap();
    assert_eq!(d.objects.len(), 1);
    assert_eq!(r.unknown_properties, 0);
}

#[test]
fn json_null_is_absent() {
    let objs = format!(
        r#"{ART},{SHAPE}}},{{"type":"Animation","id":3,"duration":1}},{{"type":"KeyedProperty","id":4,"parentId":3,"objectId":2,"property":"y"}},{{"type":"Keyframe","id":5,"parentId":4,"time":0,"value":0,"interp":null}}"#
    );
    let (d, _) = load(&objs).unwrap();
    assert_eq!(d.objects[4].reference(props::INTERP), None);
}

#[test]
fn rejects_bad_values() {
    let bad = |f: &str| load(&shape_with(f)).unwrap_err();
    assert_eq!(
        load(r#"{"type":"Artboard","id":1.0,"width":1,"height":1}"#).unwrap_err(),
        FormatError::BadValue { id: 0, field: "id" }
    );
    assert_eq!(
        bad(r#""name":5"#),
        FormatError::BadValue {
            id: 2,
            field: "name"
        }
    );
    assert_eq!(
        bad(r#""x":1e39"#),
        FormatError::InvalidNumber { id: 2, field: "x" }
    );
    assert!(matches!(
        bad(r#""x":1e999"#),
        FormatError::InvalidNumber { .. } | FormatError::Json(_)
    ));
    assert_eq!(
        load(r#"{"type":"Animation","id":2,"duration":1,"loop":"bounce"}"#).unwrap_err(),
        FormatError::BadValue {
            id: 2,
            field: "loop"
        }
    );
    let kp = format!(
        r#"{ART},{SHAPE}}},{{"type":"Animation","id":3,"duration":1}},{{"type":"KeyedProperty","id":4,"parentId":3,"objectId":2,"property":"nope"}}"#
    );
    assert_eq!(
        load(&kp.replace(r#""nope""#, "true")).unwrap_err(),
        FormatError::BadValue {
            id: 4,
            field: "property"
        }
    );
    // An unknown property name is forward-compatible, not an error.
    let (d, r) = load(&format!(
        r#"{kp},{{"type":"Keyframe","id":5,"parentId":4,"time":0,"value":1}}"#
    ))
    .unwrap();
    assert_eq!(d.objects.len(), 3);
    assert_eq!(r.dropped_objects, 2);
    let color = format!(
        r#"{ART},{SHAPE}}},{{"type":"Fill","id":3,"parentId":2}},{{"type":"SolidColor","id":4,"parentId":3,"color":"blue"}}"#
    );
    assert_eq!(
        load(&color).unwrap_err(),
        FormatError::InvalidColor("blue".into())
    );
}

#[test]
fn rejects_duplicate_property() {
    assert_eq!(
        load(&shape_with(r#""x":1,"x":2"#)).unwrap_err(),
        FormatError::DuplicateProperty { id: 2, field: "x" }
    );
}

#[test]
fn rejects_too_many_objects() {
    let objs = vec![r#"{"type":"Zz"}"#; 100_001].join(",");
    assert_eq!(
        load(&objs).unwrap_err(),
        FormatError::TooManyObjects(100_001)
    );
}

#[test]
fn rejects_too_large() {
    let big = vec![b' '; MAX_BYTES + 1];
    assert!(matches!(
        from_bytes(&big),
        Err(FormatError::TooLarge { .. })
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
        let mut bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
        assert!(from_bytes(&bytes).is_err());
        bytes.insert(0, b'{');
        assert!(from_bytes(&bytes).is_err());
    }
}

#[test]
fn from_bytes_detects_both() {
    let d = doc(vec![artboard()]);
    assert_eq!(from_bytes(&write_binary(&d)).unwrap().0, d);
    let mut text = b"\n  ".to_vec();
    text.extend(write_json(&d).as_bytes());
    assert_eq!(from_bytes(&text).unwrap().0, d);
    assert_eq!(from_bytes(b"nope").unwrap_err(), FormatError::WrongFormat);
}

#[test]
fn field_order_does_not_matter() {
    let text = r#"{"objects":[{"id":1,"width":200,"height":100,"type":"Artboard"}],"minRuntime":{"major":1,"minor":0},"version":{"major":1,"minor":0},"format":"vbie"}"#;
    assert_eq!(read_json(text.as_bytes()).unwrap().0, doc(vec![artboard()]));
}

#[test]
fn float_text_round_trips() {
    let mut x: u64 = 0x1234_5678_9abc_def1;
    let mut next = || {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (x >> 32) as u32
    };
    let mut cases = vec![(-0.0f32).to_bits(), f32::MAX.to_bits(), 1u32];
    cases.extend((0..10_000).map(|_| next()));
    for b in cases {
        let f = f32::from_bits(b);
        if !f.is_finite() {
            continue;
        }
        let shape = obj(
            types::SHAPE,
            &[
                (props::ID, Value::Id(2)),
                (props::PARENT_ID, Value::Id(1)),
                (props::X, Value::Float(f)),
            ],
        );
        let d = doc(vec![artboard(), shape]);
        let (back, _) = read_json(write_json(&d).as_bytes()).unwrap();
        let Some(Value::Float(g)) = back.objects[1].get(props::X) else {
            panic!("x missing");
        };
        assert_eq!(g.to_bits(), b);
    }
}

#[test]
fn string_escapes_round_trip() {
    let name = "Bọ \"x\" \\ é\n";
    let mut a = artboard();
    a.properties.push(Property {
        key: props::NAME,
        value: Value::String(name.into()),
    });
    let d = doc(vec![a]);
    assert_eq!(read_json(write_json(&d).as_bytes()).unwrap().0, d);
    assert_eq!(read_binary(&write_binary(&d)).unwrap().0, d);
}

#[test]
fn null_then_value_is_duplicate() {
    assert_eq!(
        load(&shape_with(r#""x":null,"x":2"#)).unwrap_err(),
        FormatError::DuplicateProperty { id: 2, field: "x" }
    );
}

#[test]
fn rejects_duplicate_type_key() {
    let o = r#"{"type":"Artboard","type":"Shape","id":1,"width":1,"height":1}"#;
    assert_eq!(
        load(o).unwrap_err(),
        FormatError::DuplicateProperty {
            id: 0,
            field: "type"
        }
    );
}

#[test]
fn rejects_duplicate_root_keys() {
    for (extra, key) in [
        (r#""format":"vbie","#, "format"),
        (r#""version":{"major":1,"minor":0},"#, "version"),
        (
            r#""minRuntime":{"major":1,"minor":0},"minRuntime":{"major":1,"minor":0},"#,
            "minRuntime",
        ),
    ] {
        let text = wrap(r#"{"major":1,"minor":0}"#, extra, ART);
        assert_eq!(
            read_json(text.as_bytes()).unwrap_err(),
            FormatError::Json(format!("duplicate \"{key}\""))
        );
    }
}

#[test]
fn many_unknown_fields_are_counted_not_kept() {
    let n = 1_000_000;
    let objs = format!(
        r#"{{"type":"Artboard","id":1,"width":1,"height":1{}}}"#,
        r#","zz":0"#.repeat(n)
    );
    let (d, r) = load(&objs).unwrap();
    assert_eq!(d.objects[0].properties.len(), 3);
    assert_eq!(r.unknown_properties, n as u32);
}

#[test]
fn rejects_duplicate_known_name_not_owned() {
    // "x" is a Shape property; repeating it on an Artboard is still a duplicate.
    assert_eq!(
        load(r#"{"type":"Artboard","id":1,"width":1,"height":1,"x":1,"x":2}"#).unwrap_err(),
        FormatError::DuplicateProperty { id: 1, field: "x" }
    );
}

#[test]
fn version_gate_runs_before_objects() {
    let loop_reverse = r#"{"type":"Animation","id":1,"duration":1,"loop":"reverse"}"#;
    assert_eq!(
        read_json(
            wrap(
                r#"{"major":1,"minor":8}"#,
                r#""minRuntime":{"major":1,"minor":11},"#,
                loop_reverse
            )
            .as_bytes()
        )
        .unwrap_err(),
        FormatError::UnsupportedVersion(v(1, 11))
    );
    let string_id = r#"{"type":"Artboard","id":"one","width":1,"height":1}"#;
    assert_eq!(
        read_json(wrap(r#"{"major":2,"minor":0}"#, "", string_id).as_bytes()).unwrap_err(),
        FormatError::UnsupportedVersion(v(2, 0))
    );
}

#[test]
fn unknown_type_with_duplicate_still_seeds_orphans() {
    let objs = format!(
        r#"{ART},{{"type":"Zz","x":1,"x":2,"id":7}},{{"type":"Fill","id":8,"parentId":7}}"#
    );
    let (d, r) = load(&objs).unwrap();
    assert_eq!(d.objects.len(), 1);
    assert_eq!(d.objects[0].type_key, types::ARTBOARD);
    assert_eq!((r.unknown_types, r.dropped_objects), (1, 1));
}

#[test]
fn mask_props_round_trip_and_raise_min_runtime() {
    let masked = format!(r#"{ART},{SHAPE},"maskMode":"luminance","invert":true}}"#);
    let text = wrap(r#"{"major":1,"minor":1}"#, "", &masked);
    let (d, r) = read_json(text.as_bytes()).unwrap();
    assert_eq!(
        (r.unknown_types, r.unknown_properties, r.dropped_objects),
        (0, 0, 0)
    );
    let out = write_json(&d);
    assert!(out.contains(r#""version": { "major": 1, "minor": 1 }"#));
    assert!(out.contains(r#""minRuntime": { "major": 1, "minor": 1 }"#));
    assert!(out.contains(r#""maskMode": "luminance""#));
    assert!(out.contains(r#""invert": true"#));
    let (back, r2) = read_json(out.as_bytes()).unwrap();
    assert_eq!(
        (r2.unknown_types, r2.unknown_properties, r2.dropped_objects),
        (0, 0, 0)
    );
    assert_eq!(back.min_runtime, v(1, 1));
    assert_eq!(back.objects, d.objects);

    let plain = write_json(&doc(vec![
        artboard(),
        obj(
            types::SHAPE,
            &[(props::ID, Value::Id(2)), (props::PARENT_ID, Value::Id(1))],
        ),
    ]));
    assert!(plain.contains(r#""version": { "major": 1, "minor": 0 }"#));
    assert!(plain.contains(r#""minRuntime": { "major": 1, "minor": 0 }"#));
}

#[test]
fn text_json_round_trip_and_min_runtime_1_2() {
    let text_objs = format!(
        r##"{ART},{{"type":"FontAsset","id":2,"name":"Roboto","bytes":"AA=="}},{{"type":"Text","id":3,"parentId":1,"width":160,"height":48,"align":"center","wrap":"wrap","overflow":"clip","lineHeight":1.3,"letterSpacing":0.5}},{{"type":"TextRun","id":4,"parentId":3,"name":"body","text":"Xin chao","fontId":2,"fontSize":20,"color":"#FFABCDEF"}}"##
    );
    let doc_json = wrap(r#"{"major":1,"minor":2}"#, "", &text_objs);
    let (d, r) = read_json(doc_json.as_bytes()).unwrap();
    assert_eq!(
        (r.unknown_types, r.unknown_properties, r.dropped_objects),
        (0, 0, 0)
    );
    let out = write_json(&d);
    assert!(out.contains(r#""version": { "major": 1, "minor": 2 }"#));
    assert!(out.contains(r#""minRuntime": { "major": 1, "minor": 2 }"#));
    assert!(out.contains(r#""align": "center""#));
    assert!(out.contains(r#""wrap": "wrap""#));
    assert!(out.contains(r#""overflow": "clip""#));
    let (back, r2) = read_json(out.as_bytes()).unwrap();
    assert_eq!(
        (r2.unknown_types, r2.unknown_properties, r2.dropped_objects),
        (0, 0, 0)
    );
    assert_eq!(back.min_runtime, v(1, 2));
    assert_eq!(back.objects, d.objects);
}

#[test]
fn rig_json_round_trip_and_min_runtime_1_3() {
    let rig_objs = format!(
        r#"{ART},{{"type":"Bone","id":2,"parentId":1,"name":"Root","x":50,"y":60,"rotation":0.25,"boneLength":80}},{{"type":"Shape","id":3,"parentId":2}},{{"type":"PointsPath","id":4,"parentId":3,"closed":true}},{{"type":"Vertex","id":5,"parentId":4,"x":0,"y":0}},{{"type":"VertexWeight","id":6,"parentId":5,"boneId":2,"weight":0.75}},{{"type":"Skin","id":7,"parentId":4,"bindXX":1,"bindXY":0,"bindYX":0,"bindYY":1,"bindTX":10,"bindTY":20}},{{"type":"SkinBone","id":8,"parentId":7,"boneId":2,"bindXX":1,"bindXY":0,"bindYX":0,"bindYY":1,"bindTX":50,"bindTY":60}}"#
    );
    let doc_json = wrap(r#"{"major":1,"minor":3}"#, "", &rig_objs);
    let (d, r) = read_json(doc_json.as_bytes()).unwrap();
    assert_eq!(
        (r.unknown_types, r.unknown_properties, r.dropped_objects),
        (0, 0, 0)
    );
    let out = write_json(&d);
    assert!(out.contains(r#""version": { "major": 1, "minor": 3 }"#));
    assert!(out.contains(r#""minRuntime": { "major": 1, "minor": 3 }"#));
    assert!(out.contains(r#""boneLength": 80"#));
    let (back, r2) = read_json(out.as_bytes()).unwrap();
    assert_eq!(
        (r2.unknown_types, r2.unknown_properties, r2.dropped_objects),
        (0, 0, 0)
    );
    assert_eq!(back.min_runtime, v(1, 3));
    assert_eq!(back.objects, d.objects);
}

#[test]
fn constraints_json_round_trip_and_min_runtime_1_4() {
    let constraint_objs = format!(
        r#"{ART},{{"type":"Bone","id":2,"parentId":1,"boneLength":60}},{{"type":"Shape","id":3,"parentId":1}},{{"type":"IKConstraint","id":4,"parentId":2,"constraintTargetId":3,"strength":0.9,"invertDirection":true,"chainCount":2}},{{"type":"DistanceConstraint","id":5,"parentId":2,"constraintTargetId":3,"distance":45,"distanceMode":"max"}},{{"type":"FollowPathConstraint","id":6,"parentId":2,"constraintTargetId":3,"pathOffset":0.5,"orient":true,"offsetAngle":0.25}}"#
    );
    let doc_json = wrap(r#"{"major":1,"minor":4}"#, "", &constraint_objs);
    let (d, r) = read_json(doc_json.as_bytes()).unwrap();
    assert_eq!(
        (r.unknown_types, r.unknown_properties, r.dropped_objects),
        (0, 0, 0)
    );
    let out = write_json(&d);
    assert!(out.contains(r#""version": { "major": 1, "minor": 4 }"#));
    assert!(out.contains(r#""minRuntime": { "major": 1, "minor": 4 }"#));
    assert!(out.contains(r#""distanceMode": "max""#));
    let (back, r2) = read_json(out.as_bytes()).unwrap();
    assert_eq!(
        (r2.unknown_types, r2.unknown_properties, r2.dropped_objects),
        (0, 0, 0)
    );
    assert_eq!(back.min_runtime, v(1, 4));
    assert_eq!(back.objects, d.objects);
}

#[test]
fn layer_effects_require_runtime_1_5_in_json_and_binary() {
    let effect = obj(
        types::SHAPE,
        &[
            (props::ID, Value::Id(2)),
            (props::PARENT_ID, Value::Id(1)),
            (props::EFFECT_MODE, Value::Enum(2)),
            (props::EFFECT_RADIUS, Value::Float(6.0)),
            (props::EFFECT_COLOR, Value::Color(0xc000dfff)),
        ],
    );
    let d = doc(vec![artboard(), effect]);
    let text = write_json(&d);
    assert!(text.contains(r#""minRuntime": { "major": 1, "minor": 5 }"#));
    assert!(text.contains(r#""effectMode": "glow""#));
    for bytes in [text.into_bytes(), write_binary(&d)] {
        let (back, report) = from_bytes(&bytes).unwrap();
        assert_eq!(back.min_runtime, v(1, 5));
        assert_eq!(back.objects, d.objects);
        assert_eq!(report.unknown_properties, 0);
    }
}

#[test]
fn a_keyed_property_counts_towards_min_runtime() {
    let json = r#"{"format":"vbie","version":{"major":1,"minor":0},"minRuntime":{"major":1,"minor":0},"objects":[
{"type":"Artboard","id":1,"name":"A","width":10,"height":10},
{"type":"ViewModel","id":4,"name":"VM"},
{"type":"ViewModelProperty","id":5,"parentId":4,"name":"n","vmKind":"number"},
{"type":"PropertyBinding","id":6,"parentId":1,"vmPropertyId":5,"targetProperty":"n"},
{"type":"Animation","id":2,"name":"Count","duration":1},
{"type":"KeyedProperty","id":3,"parentId":2,"objectId":6,"property":"progress"}]}"#;
    let doc = vbie_format::read_json(json.as_bytes());
    let doc = doc.map(|d| d.0).unwrap();
    assert_eq!(
        doc.required_runtime(),
        vbie_format::Version {
            major: 1,
            minor: 10
        }
    );
}
