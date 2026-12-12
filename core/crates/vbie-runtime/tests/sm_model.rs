//! State machine lookup, inputs by name and budgets (Calls 4, 5).

mod common;

use common::{BASIC, file, sm};
use vbie_runtime::{InputInfo, InputValue, Instance, RuntimeError};

fn err(r: Result<Instance, RuntimeError>) -> RuntimeError {
    match r {
        Err(e) => e,
        Ok(_) => panic!("expected an error"),
    }
}

#[test]
fn state_machine_lookup() {
    let f = file(BASIC);
    let e = err(Instance::new(f.clone(), None, Some("Nope")));
    assert_eq!(e, RuntimeError::StateMachineNotFound("Nope".into()));
    assert_eq!(e.to_string(), r#"state machine "Nope" not found"#);
    assert!(Instance::new(f, None, Some("SM")).is_ok());
}

#[test]
fn state_machine_belongs_to_the_artboard_of_its_animations() {
    let f = file(&format!(
        r#"{BASIC},
{{"type":"Artboard","id":60,"name":"B","width":10,"height":10}},
{{"type":"Shape","id":61,"parentId":60,"x":0,"y":0}},
{{"type":"Animation","id":62,"name":"BX","duration":1}},
{{"type":"KeyedProperty","id":63,"parentId":62,"objectId":61,"property":"x"}},
{{"type":"Keyframe","id":64,"parentId":63,"time":0,"value":5}},
{{"type":"StateMachine","id":130,"name":"SMB"}},
{{"type":"StateMachineLayer","id":131,"parentId":130}},
{{"type":"AnimationState","id":132,"parentId":131,"animationId":62}}"#
    ));
    assert!(Instance::new(f.clone(), Some("B"), Some("SMB")).is_ok());
    assert_eq!(
        err(Instance::new(f, None, Some("SMB"))),
        RuntimeError::StateMachineNotFound("SMB".into())
    );
}

#[test]
fn inputs_by_name() {
    let mut i = sm("");
    assert!(!i.set_bool("nope", true));
    assert!(!i.set_bool("level", true));
    assert!(!i.set_number("level", f32::NAN));
    assert!(i.set_number("level", 0.7));
    assert_eq!(i.get_number("level"), Some(0.7));
    assert_eq!(i.get_bool("go"), Some(false));
    assert_eq!(i.get_bool("level"), None);
    assert!(!i.fire_trigger("go"));
    assert!(i.fire_trigger("fire"));
    let info = |name: &str, value| InputInfo {
        name: name.into(),
        value,
    };
    assert_eq!(
        i.inputs(),
        [
            info("go", InputValue::Bool(false)),
            info("level", InputValue::Number(0.7)),
            info("fire", InputValue::Trigger),
        ]
    );
    let dup = sm(r#"{"type":"BoolInput","id":121,"parentId":100,"name":"go","boolValue":true}"#);
    assert_eq!(dup.get_bool("go"), Some(false));
}

#[test]
fn no_state_machine_instance_has_no_inputs() {
    let mut i = Instance::new(file(BASIC), None, None).unwrap();
    assert!(!i.set_bool("go", true));
    assert!(i.inputs().is_empty());
}

#[test]
fn budgets_are_enforced() {
    let states: Vec<String> = (0..1022)
        .map(|n| {
            format!(
                r#"{{"type":"AnimationState","id":{},"parentId":110,"animationId":10}}"#,
                1000 + n
            )
        })
        .collect();
    let f = file(&format!("{BASIC},\n{}", states.join(",\n")));
    assert_eq!(
        err(Instance::new(f, None, Some("SM"))),
        RuntimeError::NotSupported("state machine with more than 1024 states")
    );
    let f = file(&format!("{BASIC},\n{}", states[..1018].join(",\n")));
    assert!(Instance::new(f, None, Some("SM")).is_ok());
    let listeners: Vec<String> = (0..257)
        .map(|n| {
            format!(
                r#"{{"type":"Listener","id":{},"parentId":100,"targetId":2}}"#,
                1000 + n
            )
        })
        .collect();
    let f = file(&format!("{BASIC},\n{}", listeners.join(",\n")));
    assert_eq!(
        err(Instance::new(f, None, Some("SM"))),
        RuntimeError::NotSupported("state machine with more than 256 listeners")
    );
    let f = file(&format!("{BASIC},\n{}", listeners[..256].join(",\n")));
    assert!(Instance::new(f, None, Some("SM")).is_ok());
}

#[test]
fn the_first_state_machine_of_a_name_wins() {
    let f = file(&format!(
        r#"{BASIC},
{{"type":"StateMachine","id":130,"name":"SM"}},
{{"type":"BoolInput","id":131,"parentId":130,"name":"other"}}"#
    ));
    let i = Instance::new(f, None, Some("SM")).unwrap();
    let names: Vec<_> = i.inputs().into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["go", "level", "fire"]);
}
