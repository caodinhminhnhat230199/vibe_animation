use vbie_format::{
    Document, FormatError, LoadReport, Object, Property, Value, Version, read_binary, write_binary,
    write_json,
};
use vbie_schema::{props, types};

fn obj(type_key: u16, props: &[(u16, Value)]) -> Object {
    Object {
        type_key,
        properties: props
            .iter()
            .map(|(key, value)| Property {
                key: *key,
                value: value.clone(),
            })
            .collect(),
    }
}

fn v(major: u16, minor: u16) -> Version {
    Version { major, minor }
}

fn artboard(width: f32) -> Object {
    obj(
        types::ARTBOARD,
        &[
            (props::ID, Value::Id(1)),
            (props::WIDTH, Value::Float(width)),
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

fn varuint(out: &mut Vec<u8>, mut n: u32) {
    while n >= 0x80 {
        out.push((n & 0x7f) as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn header(major: u16, minor: u16, rmaj: u16, rmin: u16, flags: u32) -> Vec<u8> {
    let mut b = b"VBIE".to_vec();
    for n in [major, minor, rmaj, rmin] {
        b.extend(n.to_le_bytes());
    }
    b.extend(flags.to_le_bytes());
    b
}

/// One raw object: type key + (key, value bytes) pairs.
fn raw(type_key: u32, props: &[(u32, &[u8])]) -> Vec<u8> {
    let mut b = Vec::new();
    varuint(&mut b, type_key);
    varuint(&mut b, props.len() as u32);
    for (k, val) in props {
        varuint(&mut b, *k);
        varuint(&mut b, val.len() as u32);
        b.extend(*val);
    }
    b
}

fn file(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut b = header(1, 0, 1, 0, 0);
    varuint(&mut b, objects.len() as u32);
    for o in objects {
        b.extend(o);
    }
    b
}

fn f32b(x: f32) -> [u8; 4] {
    x.to_le_bytes()
}

fn all_types_doc() -> Document {
    doc(vec![
        obj(
            types::ARTBOARD,
            &[
                (props::ID, Value::Id(1)),
                (props::NAME, Value::String("Bọ \"x\" é".into())),
                (props::WIDTH, Value::Float(200.0)),
                (props::HEIGHT, Value::Float(100.0)),
            ],
        ),
        obj(
            types::SHAPE,
            &[
                (props::ID, Value::Id(2)),
                (props::PARENT_ID, Value::Id(1)),
                (props::X, Value::Float(1.5)),
                (props::SCALE_X, Value::Float(2.0)),
            ],
        ),
        obj(
            types::RECT,
            &[
                (props::ID, Value::Id(3)),
                (props::PARENT_ID, Value::Id(2)),
                (props::WIDTH, Value::Float(10.0)),
                (props::HEIGHT, Value::Float(20.0)),
            ],
        ),
        obj(
            types::FILL,
            &[
                (props::ID, Value::Id(4)),
                (props::PARENT_ID, Value::Id(2)),
                (props::FILL_RULE, Value::Enum(1)),
            ],
        ),
        obj(
            types::SOLID_COLOR,
            &[
                (props::ID, Value::Id(5)),
                (props::PARENT_ID, Value::Id(4)),
                (props::COLOR, Value::Color(0xFF3B5BDB)),
            ],
        ),
        obj(
            types::ANIMATION,
            &[
                (props::ID, Value::Id(6)),
                (props::DURATION, Value::Float(2.0)),
                (props::LOOP, Value::Enum(2)),
            ],
        ),
        obj(
            types::KEYED_PROPERTY,
            &[
                (props::ID, Value::Id(7)),
                (props::PARENT_ID, Value::Id(6)),
                (props::OBJECT_ID, Value::Id(2)),
                (props::PROPERTY, Value::Uint(props::X as u32)),
            ],
        ),
        obj(
            types::KEYFRAME,
            &[
                (props::ID, Value::Id(8)),
                (props::PARENT_ID, Value::Id(7)),
                (props::TIME, Value::Float(0.5)),
                (props::VALUE, Value::Float(3.0)),
                (props::INTERP, Value::Id(9)),
            ],
        ),
        obj(
            types::CUBIC_INTERPOLATOR,
            &[
                (props::ID, Value::Id(9)),
                (props::X1, Value::Float(0.25)),
                (props::Y1, Value::Float(0.1)),
                (props::X2, Value::Float(0.25)),
                (props::Y2, Value::Float(1.0)),
            ],
        ),
    ])
}

#[test]
fn writes_exact_bytes_for_minimal_artboard() {
    let bytes = write_binary(&doc(vec![artboard(200.0)]));
    let want: Vec<u8> = vec![
        0x56, 0x42, 0x49, 0x45, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0,    // header
        0x01, // objectCount
        0x01, 0x03, // Artboard, 3 properties
        0x01, 0x01, 0x01, // id = 1
        0x09, 0x04, 0x00, 0x00, 0x48, 0x43, // width
        0x0a, 0x04, 0x00, 0x00, 0xc8, 0x42, // height
    ];
    assert_eq!(bytes, want);
}

#[test]
fn reads_what_it_writes() {
    let d = all_types_doc();
    let bytes = write_binary(&d);
    assert!(bytes.windows(2).any(|w| w == [0xac, 0x02]));
    let (back, report) = read_binary(&bytes).unwrap();
    assert_eq!(back, d);
    assert_eq!(
        report,
        LoadReport {
            source_version: v(1, 0),
            ..LoadReport::default()
        }
    );
}

#[test]
fn getters_use_defaults() {
    let o = obj(types::SHAPE, &[(props::ID, Value::Id(2))]);
    assert_eq!(o.id(), 2);
    assert_eq!(o.parent_id(), None);
    assert_eq!(o.float(props::SCALE_X), 1.0);
    assert_eq!(o.float(props::X), 0.0);
    assert_eq!(o.string(props::NAME), "");
    assert_eq!(o.uint(props::LOOP), 0);
    assert_eq!(o.color(props::COLOR), 0);
    let o = obj(
        types::SHAPE,
        &[
            (props::X, Value::Float(4.0)),
            (props::PARENT_ID, Value::Id(1)),
            (props::NAME, Value::String("n".into())),
            (props::COLOR, Value::Color(7)),
            (props::LOOP, Value::Enum(2)),
        ],
    );
    assert_eq!(o.id(), 0);
    assert_eq!(o.float(props::X), 4.0);
    assert_eq!(o.reference(props::PARENT_ID), Some(1));
    assert_eq!(o.string(props::NAME), "n");
    assert_eq!(o.color(props::COLOR), 7);
    assert_eq!(o.uint(props::LOOP), 2);
}

#[test]
fn skips_unknown_type_and_property() {
    let bytes = file(&[
        raw(999, &[(1, &[9])]),
        raw(
            1,
            &[
                (1, &[1]),
                (9, &f32b(200.0)),
                (10, &f32b(100.0)),
                (450, &[1, 2, 3]),
            ],
        ),
    ]);
    let (d, r) = read_binary(&bytes).unwrap();
    assert_eq!(d.objects.len(), 1);
    assert_eq!((r.unknown_types, r.unknown_properties), (1, 1));
    // type key above u16 is unknown too
    let (d, r) = read_binary(&file(&[raw(70_000, &[])])).unwrap();
    assert!(d.objects.is_empty());
    assert_eq!(r.unknown_types, 1);
}

#[test]
fn property_not_owned_by_type_is_unknown() {
    let bytes = file(&[raw(
        1,
        &[
            (1, &[1]),
            (4, &f32b(1.0)),
            (9, &f32b(2.0)),
            (10, &f32b(3.0)),
        ],
    )]);
    let (d, r) = read_binary(&bytes).unwrap();
    assert_eq!(d.objects[0].properties.len(), 3);
    assert_eq!(r.unknown_properties, 1);
}

#[test]
fn rejects_bad_header() {
    assert_eq!(
        read_binary(&[0; 15]),
        Err(FormatError::Truncated { offset: 0 })
    );
    let mut b = header(1, 0, 1, 0, 0);
    b[3] = b'F';
    b.push(0);
    assert_eq!(read_binary(&b), Err(FormatError::WrongFormat));
    let cases = [
        (
            header(2, 0, 1, 0, 0),
            FormatError::UnsupportedVersion(v(2, 0)),
        ),
        (
            header(1, 0, 1, 12, 0),
            FormatError::UnsupportedVersion(v(1, 12)),
        ),
        (header(1, 0, 1, 0, 1), FormatError::UnsupportedFlags(1)),
    ];
    for (mut b, err) in cases {
        b.push(0);
        assert_eq!(read_binary(&b), Err(err));
    }
}

#[test]
fn accepts_min_runtime_1_1() {
    let mut b = header(1, 1, 1, 1, 0);
    b.push(0);
    assert_eq!(read_binary(&b).unwrap().0.min_runtime, v(1, 1));
}

#[test]
fn accepts_minor_above_supported() {
    let mut b = header(1, 12, 1, 0, 0);
    b.push(0);
    let (d, r) = read_binary(&b).unwrap();
    assert!(d.objects.is_empty());
    assert_eq!(r.source_version, v(1, 12));
}

fn artboard_with(extra: (u32, &[u8])) -> Vec<u8> {
    let mut props: Vec<(u32, &[u8])> = vec![(1, &[1])];
    props.push(extra);
    file(&[raw(1, &props)])
}

#[test]
fn rejects_bad_values() {
    let bad = |field| FormatError::BadValue { id: 1, field };
    assert_eq!(
        read_binary(&artboard_with((9, &[0, 0, 0]))),
        Err(bad("width"))
    );
    assert_eq!(
        read_binary(&artboard_with((9, &f32b(f32::NAN)))),
        Err(FormatError::InvalidNumber {
            id: 1,
            field: "width"
        })
    );
    assert_eq!(
        read_binary(&artboard_with((9, &f32b(f32::INFINITY)))),
        Err(FormatError::InvalidNumber {
            id: 1,
            field: "width"
        })
    );
    assert_eq!(
        read_binary(&artboard_with((3, &[0xff, 0xfe]))),
        Err(bad("name"))
    );
    let anim = file(&[raw(300, &[(1, &[1]), (301, &[3])])]);
    assert_eq!(read_binary(&anim), Err(bad("loop")));
    let id = file(&[raw(1, &[(1, &[0x80, 0x00])])]);
    assert_eq!(
        read_binary(&id),
        Err(FormatError::BadValue { id: 0, field: "id" })
    );
    // color length, bool-like checks via color, uint with trailing garbage
    let sc = file(&[raw(201, &[(1, &[1]), (201, &[1, 2])])]);
    assert_eq!(
        read_binary(&sc),
        Err(FormatError::BadValue {
            id: 1,
            field: "color"
        })
    );
    let kp = file(&[raw(301, &[(1, &[1]), (303, &[0x80])])]);
    assert_eq!(
        read_binary(&kp),
        Err(FormatError::BadValue {
            id: 1,
            field: "property"
        })
    );
    // missing id
    assert_eq!(
        read_binary(&file(&[raw(1, &[])])),
        Err(FormatError::MissingProperty { id: 0, field: "id" })
    );
}

#[test]
fn rejects_duplicate_property() {
    let w = f32b(1.0);
    let b = file(&[raw(1, &[(1, &[1]), (9, &w), (9, &w)])]);
    assert_eq!(
        read_binary(&b),
        Err(FormatError::DuplicateProperty {
            id: 1,
            field: "width"
        })
    );
}

#[test]
fn rejects_trailing_bytes() {
    let mut b = write_binary(&doc(vec![artboard(2.0)]));
    let n = b.len();
    b.push(0);
    assert_eq!(
        read_binary(&b),
        Err(FormatError::TrailingBytes { offset: n })
    );
}

#[test]
fn rejects_too_many_objects_and_too_large() {
    let mut b = header(1, 0, 1, 0, 0);
    varuint(&mut b, 100_001);
    assert_eq!(read_binary(&b), Err(FormatError::TooManyObjects(100_001)));
    assert!(matches!(
        read_binary(&vec![0; 16 * 1024 * 1024 + 1]),
        Err(FormatError::TooLarge { .. })
    ));
}

#[test]
fn every_truncation_is_an_error() {
    let bytes = write_binary(&all_types_doc());
    for n in 0..bytes.len() {
        assert!(read_binary(&bytes[..n]).is_err(), "cut at {n}");
    }
}

#[test]
fn bitflips_never_panic() {
    let bytes = write_binary(&all_types_doc());
    for i in 0..bytes.len() {
        for mask in [0xff, 0x01] {
            let mut b = bytes.clone();
            b[i] ^= mask;
            let _ = read_binary(&b);
        }
    }
}

#[test]
fn huge_counts_fail_before_allocation() {
    let max = [0xff, 0xff, 0xff, 0xff, 0x0f];
    let mut b = header(1, 0, 1, 0, 0);
    b.push(1);
    b.push(1);
    b.extend(max);
    assert!(matches!(
        read_binary(&b),
        Err(FormatError::Truncated { .. })
    ));
    let mut b = header(1, 0, 1, 0, 0);
    b.extend([1, 1, 1]);
    b.push(1);
    b.extend(max);
    assert!(matches!(
        read_binary(&b),
        Err(FormatError::Truncated { .. })
    ));
    let mut b = header(1, 0, 1, 0, 0);
    b.extend(max);
    assert_eq!(
        read_binary(&b),
        Err(FormatError::TooManyObjects(u32::MAX as usize))
    );
}

#[test]
fn many_unknown_properties_are_counted_not_kept() {
    // 1 M zero-length unknown properties: skipped at read time, never buffered.
    let mut b = file(&[]);
    b.truncate(16);
    varuint(&mut b, 1);
    varuint(&mut b, 1);
    let n = 1_000_000u32;
    varuint(&mut b, 3 + n);
    for (k, val) in [(1u32, &[1u8][..]), (9, &f32b(1.0)), (10, &f32b(1.0))] {
        varuint(&mut b, k);
        varuint(&mut b, val.len() as u32);
        b.extend(val);
    }
    for _ in 0..n {
        b.extend([50, 0]);
    }
    let (d, r) = read_binary(&b).unwrap();
    assert_eq!(d.objects[0].properties.len(), 3);
    assert_eq!(r.unknown_properties, n);
}

#[test]
fn writers_raise_min_runtime_to_newest_entry_used() {
    // Every P1a entry is since 1.0, so a 0.0 document that uses any is written as 1.0.
    let mut d = doc(vec![artboard(10.0)]);
    d.min_runtime = v(0, 0);
    assert_eq!(&write_binary(&d)[8..12], &[1, 0, 0, 0]);
    assert!(vbie_format::write_json(&d).contains("\"minRuntime\": { \"major\": 1, \"minor\": 0 }"));
    // Nothing used: the document's own value stands.
    let empty = Document {
        min_runtime: v(0, 0),
        objects: vec![],
    };
    assert_eq!(&write_binary(&empty)[8..12], &[0, 0, 0, 0]);
}

#[test]
fn writers_stamp_the_newest_entry_as_version() {
    let mut d = doc(vec![artboard(10.0)]);
    assert_eq!(&write_binary(&d)[4..12], &[1, 0, 0, 0, 1, 0, 0, 0]);
    assert!(write_json(&d).contains("\"version\": { \"major\": 1, \"minor\": 0 }"));
    // Interaction entries are since 1.1 but skippable: the version rises, minRuntime does not.
    let name = |s: &str| (props::NAME, Value::String(s.into()));
    d.objects.push(obj(
        types::STATE_MACHINE,
        &[(props::ID, Value::Id(2)), name("SM")],
    ));
    d.objects.push(obj(
        types::BOOL_INPUT,
        &[
            (props::ID, Value::Id(3)),
            (props::PARENT_ID, Value::Id(2)),
            name("go"),
            (props::BOOL_VALUE, Value::Bool(true)),
        ],
    ));
    assert_eq!(&write_binary(&d)[4..12], &[1, 0, 1, 0, 1, 0, 0, 0]);
    let json = write_json(&d);
    assert!(json.contains("\"version\": { \"major\": 1, \"minor\": 1 }"));
    assert!(json.contains("\"minRuntime\": { \"major\": 1, \"minor\": 0 }"));
}

#[test]
fn binary_unknown_type_with_duplicate_still_seeds_orphans() {
    let bytes = file(&[
        raw(1, &[(1, &[1]), (9, &f32b(10.0)), (10, &f32b(10.0))]),
        raw(999, &[(4, &f32b(1.0)), (4, &f32b(2.0)), (1, &[7])]),
        raw(200, &[(1, &[8]), (2, &[7])]),
    ]);
    let (d, r) = read_binary(&bytes).unwrap();
    assert_eq!(d.objects.len(), 1);
    assert_eq!(d.objects[0].type_key, types::ARTBOARD);
    assert_eq!((r.unknown_types, r.dropped_objects), (1, 1));
}

fn id_obj(type_key: u16, id: u32, parent: u32, rest: &[(u16, Value)]) -> Object {
    let mut ps = vec![
        (props::ID, Value::Id(id)),
        (props::PARENT_ID, Value::Id(parent)),
    ];
    ps.extend(rest.iter().cloned());
    obj(type_key, &ps)
}

fn p1b_doc() -> Document {
    use Value::{Bool, Color, Enum, Float, Id, Uint};
    let art = artboard(200.0);
    let g = |i, p| id_obj(types::GROUP, i, p, &[(props::OPACITY, Float(0.5))]);
    let sc = |i, p, c| id_obj(types::SOLID_COLOR, i, p, &[(props::COLOR, Color(c))]);
    let stop = |i, p, pos, c| {
        id_obj(
            types::GRADIENT_STOP,
            i,
            p,
            &[(props::POSITION, Float(pos)), (props::COLOR, Color(c))],
        )
    };
    doc(vec![
        art,
        g(2, 1),
        g(3, 2),
        id_obj(types::SHAPE, 4, 3, &[(props::BLEND_MODE, Enum(11))]),
        id_obj(
            types::RECT,
            5,
            4,
            &[
                (props::WIDTH, Float(4.0)),
                (props::HEIGHT, Float(5.0)),
                (props::CORNER_RADIUS, Float(1.0)),
            ],
        ),
        id_obj(
            types::ELLIPSE,
            6,
            4,
            &[(props::WIDTH, Float(4.0)), (props::HEIGHT, Float(5.0))],
        ),
        id_obj(
            types::POLYGON,
            7,
            4,
            &[
                (props::WIDTH, Float(4.0)),
                (props::HEIGHT, Float(5.0)),
                (props::POINTS, Uint(6)),
            ],
        ),
        id_obj(
            types::STAR,
            8,
            4,
            &[
                (props::WIDTH, Float(4.0)),
                (props::HEIGHT, Float(5.0)),
                (props::INNER_RADIUS, Float(0.4)),
            ],
        ),
        id_obj(types::POINTS_PATH, 9, 4, &[(props::CLOSED, Bool(true))]),
        id_obj(types::VERTEX, 10, 9, &[(props::X, Float(1.0))]),
        id_obj(
            types::VERTEX,
            11,
            9,
            &[
                (props::VERTEX_KIND, Enum(1)),
                (props::IN_X, Float(1.0)),
                (props::OUT_Y, Float(2.0)),
            ],
        ),
        id_obj(types::FILL, 12, 4, &[]),
        sc(13, 12, 0xFF112233),
        id_obj(types::FILL, 14, 4, &[]),
        id_obj(
            types::LINEAR_GRADIENT,
            15,
            14,
            &[(props::END_X, Float(3.0))],
        ),
        stop(16, 15, 0.0, 1),
        stop(17, 15, 1.0, 2),
        id_obj(types::FILL, 18, 4, &[]),
        id_obj(
            types::RADIAL_GRADIENT,
            19,
            18,
            &[(props::RADIUS, Float(3.0))],
        ),
        stop(20, 19, 0.0, 1),
        id_obj(
            types::STROKE,
            21,
            4,
            &[(props::CAP, Enum(1)), (props::JOIN, Enum(2))],
        ),
        sc(22, 21, 0xFF445566),
        id_obj(
            types::TRIM_PATH,
            23,
            21,
            &[(props::MODE, Enum(1)), (props::END, Float(0.5))],
        ),
        id_obj(types::DASH, 24, 21, &[(props::OFFSET, Float(1.0))]),
        id_obj(types::DASH_SEGMENT, 25, 24, &[(props::LENGTH, Float(2.0))]),
        id_obj(types::DASH_SEGMENT, 26, 24, &[(props::LENGTH, Float(3.0))]),
        id_obj(types::STROKE, 27, 4, &[]),
        id_obj(types::LINEAR_GRADIENT, 28, 27, &[]),
        id_obj(types::STROKE, 29, 4, &[]),
        id_obj(types::RADIAL_GRADIENT, 30, 29, &[]),
        id_obj(
            types::CLIP_PATH,
            31,
            3,
            &[(props::SOURCE_ID, Id(4)), (props::FILL_RULE, Enum(1))],
        ),
        obj(
            types::IMAGE_ASSET,
            &[
                (props::ID, Id(32)),
                (props::BYTES, Value::Bytes(vec![0x89, 0x50])),
                (props::MIME, Enum(0)),
            ],
        ),
        id_obj(
            types::IMAGE,
            33,
            1,
            &[
                (props::ASSET_ID, Id(32)),
                (props::WIDTH, Float(2.0)),
                (props::HEIGHT, Float(2.0)),
            ],
        ),
        obj(
            types::ANIMATION,
            &[
                (props::ID, Id(34)),
                (props::DURATION, Float(1.0)),
                (props::SPEED, Float(2.0)),
            ],
        ),
        id_obj(
            types::KEYED_PROPERTY,
            35,
            34,
            &[
                (props::OBJECT_ID, Id(13)),
                (props::PROPERTY, Uint(u32::from(props::COLOR))),
            ],
        ),
        id_obj(
            types::KEYFRAME_COLOR,
            36,
            35,
            &[
                (props::TIME, Float(0.0)),
                (props::COLOR_VALUE, Color(5)),
                (props::INTERP, Id(37)),
            ],
        ),
        obj(types::HOLD_INTERPOLATOR, &[(props::ID, Id(37))]),
        obj(
            types::ELASTIC_INTERPOLATOR,
            &[
                (props::ID, Id(38)),
                (props::AMPLITUDE, Float(2.0)),
                (props::PERIOD, Float(0.4)),
                (props::EASING, Enum(2)),
            ],
        ),
        obj(
            types::SPRING_INTERPOLATOR,
            &[
                (props::ID, Id(39)),
                (props::MASS, Float(2.0)),
                (props::STIFFNESS, Float(50.0)),
                (props::DAMPING, Float(5.0)),
            ],
        ),
    ])
}

#[test]
fn p1b_types_round_trip() {
    let d = p1b_doc();
    let bin = write_binary(&d);
    assert_eq!(bin[8..12], [1, 0, 0, 0]);
    let (back, r) = read_binary(&bin).unwrap();
    assert_eq!(
        (
            back,
            r.unknown_types,
            r.unknown_properties,
            r.dropped_objects
        ),
        (d.clone(), 0, 0, 0)
    );
    let (back, r) = vbie_format::read_json(write_json(&d).as_bytes()).unwrap();
    assert_eq!(
        (
            back,
            r.unknown_types,
            r.unknown_properties,
            r.dropped_objects
        ),
        (d, 0, 0, 0)
    );
}

#[test]
fn image_asset_reference_type_is_checked() {
    let mut d = p1b_doc();
    for o in &mut d.objects {
        if o.type_key == types::IMAGE {
            for p in &mut o.properties {
                if p.key == props::ASSET_ID {
                    p.value = Value::Id(1);
                }
            }
        }
    }
    assert_eq!(
        read_binary(&write_binary(&d)).unwrap_err(),
        FormatError::WrongParentType {
            id: 33,
            expected: "ImageAsset"
        }
    );
}

#[test]
fn mask_props_binary_round_trip_and_min_runtime() {
    use vbie_schema::MaskMode;

    for mode in [MaskMode::Alpha, MaskMode::Luminance] {
        let d = doc(vec![
            artboard(10.0),
            obj(
                types::SHAPE,
                &[
                    (props::ID, Value::Id(2)),
                    (props::PARENT_ID, Value::Id(1)),
                    (props::MASK_MODE, Value::Enum(mode as u32)),
                    (props::INVERT, Value::Bool(true)),
                ],
            ),
        ]);
        let mut bin = write_binary(&d);
        assert_eq!(&bin[4..12], &[1, 0, 1, 0, 1, 0, 1, 0]);
        let (back, r) = read_binary(&bin).unwrap();
        assert_eq!(
            (r.unknown_types, r.unknown_properties, r.dropped_objects),
            (0, 0, 0)
        );
        assert_eq!(back.min_runtime, v(1, 1));
        assert_eq!(back.objects, d.objects);

        // minRuntime 1.12 is rejected, minRuntime 1.1 is accepted.
        bin[10] = 12;
        assert_eq!(
            read_binary(&bin).unwrap_err(),
            FormatError::UnsupportedVersion(v(1, 12))
        );
        bin[10] = 1;
        assert_eq!(read_binary(&bin).unwrap().0.min_runtime, v(1, 1));
    }
}

#[test]
fn text_binary_round_trip_and_min_runtime_1_2() {
    use vbie_schema::{TextAlign, TextOverflow, TextWrap};

    let d = doc(vec![
        artboard(10.0),
        obj(
            types::FONT_ASSET,
            &[
                (props::ID, Value::Id(2)),
                (props::NAME, Value::String("Roboto".into())),
                (props::BYTES, Value::Bytes(vec![0, 1, 0, 0])),
            ],
        ),
        obj(
            types::TEXT,
            &[
                (props::ID, Value::Id(3)),
                (props::PARENT_ID, Value::Id(1)),
                (props::WIDTH, Value::Float(120.0)),
                (props::HEIGHT, Value::Float(40.0)),
                (props::ALIGN, Value::Enum(TextAlign::Center as u32)),
                (props::WRAP, Value::Enum(TextWrap::Wrap as u32)),
                (props::OVERFLOW, Value::Enum(TextOverflow::Clip as u32)),
                (props::LINE_HEIGHT, Value::Float(1.4)),
                (props::LETTER_SPACING, Value::Float(1.5)),
            ],
        ),
        obj(
            types::TEXT_RUN,
            &[
                (props::ID, Value::Id(4)),
                (props::PARENT_ID, Value::Id(3)),
                (props::NAME, Value::String("title".into())),
                (props::TEXT, Value::String("Hello".into())),
                (props::FONT_ID, Value::Id(2)),
                (props::FONT_SIZE, Value::Float(18.0)),
                (props::COLOR, Value::Color(0xFF112233)),
            ],
        ),
    ]);
    let mut bin = write_binary(&d);
    assert_eq!(&bin[4..12], &[1, 0, 2, 0, 1, 0, 2, 0]);
    let (back, r) = read_binary(&bin).unwrap();
    assert_eq!(
        (r.unknown_types, r.unknown_properties, r.dropped_objects),
        (0, 0, 0)
    );
    assert_eq!(back.min_runtime, v(1, 2));
    assert_eq!(back.objects, d.objects);

    bin[10] = 12;
    assert_eq!(
        read_binary(&bin).unwrap_err(),
        FormatError::UnsupportedVersion(v(1, 12))
    );
}

#[test]
fn rig_binary_round_trip_and_min_runtime_1_3() {
    let d = doc(vec![
        artboard(10.0),
        obj(
            types::BONE,
            &[
                (props::ID, Value::Id(2)),
                (props::PARENT_ID, Value::Id(1)),
                (props::NAME, Value::String("Upper".into())),
                (props::X, Value::Float(10.0)),
                (props::Y, Value::Float(20.0)),
                (props::ROTATION, Value::Float(0.5)),
                (props::BONE_LENGTH, Value::Float(64.0)),
            ],
        ),
        obj(
            types::SHAPE,
            &[(props::ID, Value::Id(3)), (props::PARENT_ID, Value::Id(1))],
        ),
        obj(
            types::POINTS_PATH,
            &[(props::ID, Value::Id(4)), (props::PARENT_ID, Value::Id(3))],
        ),
        obj(
            types::VERTEX,
            &[(props::ID, Value::Id(5)), (props::PARENT_ID, Value::Id(4))],
        ),
        obj(
            types::VERTEX_WEIGHT,
            &[
                (props::ID, Value::Id(6)),
                (props::PARENT_ID, Value::Id(5)),
                (props::BONE_ID, Value::Id(2)),
                (props::WEIGHT, Value::Float(0.8)),
            ],
        ),
        obj(
            types::SKIN,
            &[
                (props::ID, Value::Id(7)),
                (props::PARENT_ID, Value::Id(4)),
                (props::BIND_TX, Value::Float(5.0)),
                (props::BIND_TY, Value::Float(6.0)),
            ],
        ),
        obj(
            types::SKIN_BONE,
            &[
                (props::ID, Value::Id(8)),
                (props::PARENT_ID, Value::Id(7)),
                (props::BONE_ID, Value::Id(2)),
                (props::BIND_TX, Value::Float(10.0)),
                (props::BIND_TY, Value::Float(20.0)),
            ],
        ),
    ]);
    let mut bin = write_binary(&d);
    assert_eq!(&bin[4..12], &[1, 0, 3, 0, 1, 0, 3, 0]);
    let (back, r) = read_binary(&bin).unwrap();
    assert_eq!(
        (r.unknown_types, r.unknown_properties, r.dropped_objects),
        (0, 0, 0)
    );
    assert_eq!(back.min_runtime, v(1, 3));
    assert_eq!(back.objects, d.objects);

    bin[10] = 12;
    assert_eq!(
        read_binary(&bin).unwrap_err(),
        FormatError::UnsupportedVersion(v(1, 12))
    );
}

#[test]
fn constraints_binary_round_trip_and_min_runtime_1_4() {
    use vbie_schema::DistanceMode;

    let d = doc(vec![
        artboard(10.0),
        obj(
            types::BONE,
            &[
                (props::ID, Value::Id(2)),
                (props::PARENT_ID, Value::Id(1)),
                (props::BONE_LENGTH, Value::Float(50.0)),
            ],
        ),
        obj(
            types::SHAPE,
            &[(props::ID, Value::Id(3)), (props::PARENT_ID, Value::Id(1))],
        ),
        obj(
            types::GROUP,
            &[(props::ID, Value::Id(4)), (props::PARENT_ID, Value::Id(1))],
        ),
        obj(
            types::IKCONSTRAINT,
            &[
                (props::ID, Value::Id(5)),
                (props::PARENT_ID, Value::Id(2)),
                (props::CONSTRAINT_TARGET_ID, Value::Id(3)),
                (props::STRENGTH, Value::Float(0.75)),
                (props::INVERT_DIRECTION, Value::Bool(true)),
                (props::CHAIN_COUNT, Value::Uint(3)),
            ],
        ),
        obj(
            types::TRANSFORM_CONSTRAINT,
            &[
                (props::ID, Value::Id(6)),
                (props::PARENT_ID, Value::Id(4)),
                (props::CONSTRAINT_TARGET_ID, Value::Id(3)),
                (props::COPY_X, Value::Bool(true)),
                (props::COPY_Y, Value::Bool(false)),
                (props::COPY_ROTATION, Value::Bool(true)),
                (props::COPY_SCALE, Value::Bool(true)),
            ],
        ),
        obj(
            types::ROTATION_CONSTRAINT,
            &[
                (props::ID, Value::Id(7)),
                (props::PARENT_ID, Value::Id(4)),
                (props::CONSTRAINT_TARGET_ID, Value::Id(3)),
                (props::OFFSET_ANGLE, Value::Float(0.5)),
            ],
        ),
        obj(
            types::SCALE_CONSTRAINT,
            &[
                (props::ID, Value::Id(8)),
                (props::PARENT_ID, Value::Id(4)),
                (props::CONSTRAINT_TARGET_ID, Value::Id(3)),
                (props::COPY_X, Value::Bool(true)),
                (props::COPY_Y, Value::Bool(true)),
            ],
        ),
        obj(
            types::DISTANCE_CONSTRAINT,
            &[
                (props::ID, Value::Id(9)),
                (props::PARENT_ID, Value::Id(4)),
                (props::CONSTRAINT_TARGET_ID, Value::Id(3)),
                (props::DISTANCE, Value::Float(42.0)),
                (props::DISTANCE_MODE, Value::Enum(DistanceMode::Max as u32)),
            ],
        ),
        obj(
            types::FOLLOW_PATH_CONSTRAINT,
            &[
                (props::ID, Value::Id(10)),
                (props::PARENT_ID, Value::Id(4)),
                (props::CONSTRAINT_TARGET_ID, Value::Id(3)),
                (props::PATH_OFFSET, Value::Float(0.25)),
                (props::ORIENT, Value::Bool(true)),
                (props::OFFSET_ANGLE, Value::Float(1.0)),
            ],
        ),
    ]);
    let mut bin = write_binary(&d);
    assert_eq!(&bin[4..12], &[1, 0, 4, 0, 1, 0, 4, 0]);
    let (back, r) = read_binary(&bin).unwrap();
    assert_eq!(
        (r.unknown_types, r.unknown_properties, r.dropped_objects),
        (0, 0, 0)
    );
    assert_eq!(back.min_runtime, v(1, 4));
    assert_eq!(back.objects, d.objects);

    bin[10] = 12;
    assert_eq!(
        read_binary(&bin).unwrap_err(),
        FormatError::UnsupportedVersion(v(1, 12))
    );
}
