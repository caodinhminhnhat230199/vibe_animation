use super::*;

#[test]
fn events_json_escapes() {
    let e = [Event {
        name: "a".into(),
        payload: "p\"q\\\n\u{1}é".into(),
    }];
    assert_eq!(
        events_json(&e),
        r#"[{"name":"a","payload":"p\"q\\\n\u0001é"}]"#
    );
    assert_eq!(events_json(&[]), "[]");
    let e = [
        Event {
            name: "x\r\t\u{1f}".into(),
            payload: String::new(),
        },
        Event {
            name: "y".into(),
            payload: "z".into(),
        },
    ];
    assert_eq!(
        events_json(&e),
        r#"[{"name":"x\r\t\u001f","payload":""},{"name":"y","payload":"z"}]"#
    );
}

#[test]
fn inputs_json_shapes() {
    let info = |name: &str, value| InputInfo {
        name: name.into(),
        value,
    };
    let inputs = [
        info("go", InputValue::Bool(true)),
        info("level", InputValue::Number(0.5)),
        info("fire", InputValue::Trigger),
    ];
    assert_eq!(
        inputs_json(&inputs),
        r#"[{"name":"go","type":"bool","value":true},{"name":"level","type":"number","value":0.5},{"name":"fire","type":"trigger"}]"#
    );
    assert_eq!(inputs_json(&[]), "[]");
    let inputs = [
        info("n", InputValue::Number(1.0)),
        info("m", InputValue::Number(-0.25)),
        info("b", InputValue::Bool(false)),
    ];
    assert_eq!(
        inputs_json(&inputs),
        r#"[{"name":"n","type":"number","value":1},{"name":"m","type":"number","value":-0.25},{"name":"b","type":"bool","value":false}]"#
    );
}

#[test]
fn fired_keeps_to_the_room_left() {
    let mut f = Fired::default();
    f.extend([0]);
    assert!(f.list.is_empty(), "no room before start");
    f.start(MAX_EVENTS - 2);
    f.extend([0, 1, 0]);
    assert_eq!(f.list, [0, 1]);
    assert_eq!(f.left(), 0);
    let defs = [EventDef {
        name: "a".into(),
        payload: String::new(),
    }];
    let mut events = Vec::new();
    f.queue(&mut events, &defs);
    assert_eq!(events.len(), 1, "an unknown index is skipped");
    assert!(f.list.is_empty());
    f.list.reserve(10 * MAX_EVENTS);
    f.start(0);
    assert!(f.list.capacity() <= 4 * MAX_EVENTS);
    assert_eq!(f.left(), MAX_EVENTS);
}
