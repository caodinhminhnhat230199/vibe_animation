//! `moveKeyframe` and `setInterpolation` (Call 6).

use super::*;

/// The stored `time` of keyframe `id`.
fn time(e: &Editor, id: u32) -> String {
    let props = stored(e, id).1.into_iter();
    props.filter(|p| p.starts_with("time:")).collect()
}

/// How many objects reference `id` through `interp`.
fn interp_refs(e: &Editor, id: u32) -> usize {
    let want = format!("interp: Id({id})");
    let all = e.document().objects.iter().map(|o| stored(e, o.id()).1);
    all.filter(|p| p.contains(&want)).count()
}

#[test]
fn move_keyframe_shifts_clamps_and_replaces() {
    let mv = |ids: Value, delta: f64| json!({"op": "moveKeyframe", "ids": ids, "delta": delta});
    for (keys, delta, id, want) in [
        (json!([9]), 0.25, 9, "0.25"),
        (json!([9]), -5.0, 9, "0.0"),
        (json!([10]), 5.0, 10, "1.0"),
    ] {
        let mut e = open("bounce");
        assert!(ok(&mut e, mv(keys, delta)).is_empty());
        assert_eq!(time(&e, id), format!("time: Float({want})"));
        assert_eq!(ids(&e).len(), 13);
    }
    // Onto an unmoved key: it is replaced, its interpolator goes with it.
    let mut e = open("bounce");
    ok(&mut e, mv(json!([10]), -1.0));
    assert_eq!(time(&e, 10), "time: Float(0.0)");
    assert_eq!(ids(&e), [1, 2, 3, 4, 5, 6, 8, 10, 11, 12, 13]);
    assert_eq!(frames(&keyed(&animations(&mut e), 6, 2, "y")), [(10, 0.0)]);

    let mut e = open("bounce");
    ok(&mut e, mv(json!([9, 12]), 0.5));
    assert_eq!(time(&e, 9), "time: Float(0.5)");
    assert_eq!(time(&e, 12), "time: Float(0.5)");
    // Two moved keys clamped onto one time: the later in file order stays.
    let mut e = open("bounce");
    ok(&mut e, mv(json!([9, 10]), 5.0));
    assert_eq!(ids(&e), [1, 2, 3, 4, 5, 6, 8, 10, 11, 12, 13]);
    assert_eq!(frames(&keyed(&animations(&mut e), 6, 2, "y")), [(10, 1.0)]);

    let mut e = open("bounce");
    let big = err(&mut e, mv(json!([9]), 1e39));
    assert_eq!(big.code(), "nonFinite");
    assert_eq!(
        big.to_string(),
        r#"property "delta" must be a finite number"#
    );
    assert_eq!(err(&mut e, mv(json!([2]), 0.1)).code(), "notKeyframe");
}

#[test]
fn set_interpolation_replaces_per_keyframe() {
    let mut e = open("bounce");
    let set =
        |ids: Value, i: Value| json!({"op": "setInterpolation", "ids": ids, "interpolation": i});
    let interp = |e: &Editor, id: u32| {
        let props = stored(e, id).1.into_iter();
        props
            .filter(|p| p.starts_with("interp:"))
            .collect::<String>()
    };
    assert!(ok(&mut e, set(json!([12]), json!({"type": "hold"}))).is_empty());
    assert_eq!(interp(&e, 12), "interp: Id(14)");
    assert_eq!(
        stored(&e, 14),
        ("HoldInterpolator", vec!["id: Id(14)".into()])
    );

    ok(&mut e, set(json!([9]), json!({"type": "linear"})));
    assert_eq!(interp(&e, 9), "");
    assert!(!ids(&e).contains(&7));

    let cubic = json!({"type": "cubic", "x1": 0.25, "y1": 0.1, "x2": 0.25, "y2": 1});
    ok(&mut e, set(json!([9, 12]), cubic));
    assert_eq!(
        (interp(&e, 9), interp(&e, 12)),
        ("interp: Id(15)".into(), "interp: Id(16)".into())
    );
    let want = [
        "x1: Float(0.25)",
        "x2: Float(0.25)",
        "y1: Float(0.1)",
        "y2: Float(1.0)",
    ];
    for id in [15, 16] {
        let (type_name, props) = stored(&e, id);
        assert_eq!(type_name, "CubicInterpolator");
        assert_eq!(props[1..], want);
        assert_eq!(interp_refs(&e, id), 1);
    }
    assert!(!ids(&e).contains(&14));

    let elastic = json!({"type": "elastic", "amplitude": 1.5});
    ok(&mut e, set(json!([10]), elastic));
    let want = vec!["amplitude: Float(1.5)".to_owned(), "id: Id(17)".into()];
    assert_eq!(stored(&e, 17), ("ElasticInterpolator", want));
    ok(&mut e, set(json!([10]), json!({"type": "spring"})));
    assert_eq!(
        stored(&e, 18),
        ("SpringInterpolator", vec!["id: Id(18)".into()])
    );
    assert!(!ids(&e).contains(&17));
    let y = keyed(&animations(&mut e), 6, 2, "y");
    let spring = json!({"type": "spring", "mass": 1, "stiffness": 100, "damping": 10});
    assert_same(&y["keyframes"][1]["interpolation"], &spring);

    let wide = json!({"type": "cubic", "x1": 1.5, "y1": 0, "x2": 0.5, "y2": 1});
    let out = err(&mut e, set(json!([9]), wide));
    assert_eq!(out.code(), "badCommand");
    assert_eq!(
        out.to_string(),
        "bad command: cubic x1 and x2 must be within 0 and 1"
    );
    let bounce = set(json!([9]), json!({"type": "bounce"})).to_string();
    let out = parse_commands(&format!("[{bounce}]")).unwrap_err();
    assert_eq!(out.code(), "badCommand");
    let wobble = json!({"type": "elastic", "easing": "wobble"});
    assert_eq!(err(&mut e, set(json!([9]), wobble)).code(), "wrongKind");
    assert_eq!(
        err(&mut e, set(json!([2]), json!({"type": "hold"}))).code(),
        "notKeyframe"
    );
}
