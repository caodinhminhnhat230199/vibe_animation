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
