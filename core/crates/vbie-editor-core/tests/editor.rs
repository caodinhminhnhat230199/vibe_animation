#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use vbie_editor_core::{Command, EditError, Editor, parse_commands};
use vbie_format::{Document, Value};
use vbie_schema::{props, types};

const BOUNCE: &str = include_str!("../../../../fixtures/bounce.vbie.json");

fn bounce() -> Editor {
    Editor::open(BOUNCE.as_bytes()).unwrap()
}

fn opened() -> Document {
    bounce().document().clone()
}

fn cmds(json: &str) -> Vec<Command> {
    parse_commands(json).unwrap()
}

fn set_x(x: i32) -> Vec<Command> {
    cmds(&format!(r#"[{{"op":"set","id":2,"key":"x","value":{x}}}]"#))
}

fn prop(e: &Editor, id: u32, key: u16) -> Option<Value> {
    let o = e.document().objects.iter().find(|o| o.id() == id)?;
    o.get(key).cloned()
}

const CREATE_DELETE: &str =
    r#"[{"op":"create","object":{"type":"Shape","parentId":1}},{"op":"delete","id":2}]"#;

#[test]
fn clear_history_preserves_the_document_and_requires_a_closed_transaction() {
    let mut editor = bounce();
    editor.apply(&set_x(99)).unwrap();
    editor.apply(&set_x(100)).unwrap();
    assert_eq!(editor.undo(), Ok(true));
    editor.begin().unwrap();
    assert_eq!(editor.clear_history(), Err(EditError::TransactionOpen));
    editor.rollback().unwrap();
    let before = editor.document().clone();
    editor.clear_history().unwrap();
    assert_eq!(editor.document(), &before);
    assert_eq!(editor.undo(), Ok(false));
    assert_eq!(editor.redo(), Ok(false));
}

#[test]
fn apply_outside_a_transaction_is_one_step() {
    let mut e = bounce();
    let before = e.document().clone();
    let cmds = cmds(
        r#"[{"op":"set","id":2,"key":"x","value":10},{"op":"set","id":2,"key":"y","value":20}]"#,
    );
    assert_eq!(e.apply(&cmds), Ok(vec![]));
    assert!(e.can_undo());
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);
    assert!(!e.can_undo());
    assert!(e.can_redo());
    assert_eq!(e.redo(), Ok(true));
    assert_eq!(prop(&e, 2, props::X), Some(Value::Float(10.0)));
    assert_eq!(prop(&e, 2, props::Y), Some(Value::Float(20.0)));
}

#[test]
fn batch_is_atomic() {
    let mut e = bounce();
    let rev = e.revision();
    let cmds = cmds(
        r#"[{"op":"set","id":2,"key":"x","value":10},{"op":"set","id":99,"key":"x","value":1}]"#,
    );
    assert_eq!(e.apply(&cmds), Err(EditError::UnknownId(99)));
    assert_eq!(e.document(), &opened());
    assert!(!e.can_undo());
    assert_eq!(e.revision(), rev);

    e.begin().unwrap();
    assert_eq!(e.apply(&cmds), Err(EditError::UnknownId(99)));
    assert_eq!(e.document(), &opened());
    assert_eq!(e.revision(), rev);
}

#[test]
fn commit_validates_and_rolls_back() {
    let mut e = bounce();
    e.begin().unwrap();
    let create = cmds(r#"[{"op":"create","object":{"type":"Rect","parentId":2}}]"#);
    assert_eq!(e.apply(&create), Ok(vec![14]));
    let rev = e.revision();
    let err = e.commit().unwrap_err();
    assert_eq!(e.revision(), rev.wrapping_add(1));
    assert_eq!(err.code(), "invalid");
    assert_eq!(
        err.to_string(),
        "invalid document: object 14 is missing required property \"width\""
    );
    assert_eq!(e.document(), &opened());
    assert!(!e.can_undo());
    e.begin().unwrap();

    // Outside a transaction the same apply fails the same way and changes nothing.
    let mut e = bounce();
    let rev = e.revision();
    assert_eq!(e.apply(&create).unwrap_err().code(), "invalid");
    assert_eq!(e.document(), &opened());
    assert_eq!(e.revision(), rev);
    assert!(!e.can_undo());
}

#[test]
fn set_coalesces_in_a_transaction() {
    let mut e = bounce();
    e.begin().unwrap();
    for x in 1..=3 {
        e.apply(&set_x(x)).unwrap();
    }
    e.commit().unwrap();
    assert_eq!(prop(&e, 2, props::X), Some(Value::Float(3.0)));
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(prop(&e, 2, props::X), Some(Value::Float(100.0)));
    assert_eq!(e.document(), &opened());
    assert!(!e.can_undo());
    assert_eq!(e.redo(), Ok(true));
    assert_eq!(prop(&e, 2, props::X), Some(Value::Float(3.0)));
}

#[test]
fn coalesced_undo_keeps_property_order() {
    // The second `name` set appends after the unsets; dropping it as coalesced must not
    // leave `name` or `x` out of place on undo.
    let mut e = bounce();
    let before = e.document().clone();
    let batch = cmds(
        r#"[{"op":"set","id":2,"key":"name","value":"B"},{"op":"unset","id":2,"key":"x"},
            {"op":"unset","id":2,"key":"name"},{"op":"set","id":2,"key":"name","value":"C"}]"#,
    );
    e.apply(&batch).unwrap();
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);
    assert_eq!(e.redo(), Ok(true));
    assert_eq!(prop(&e, 2, props::NAME), Some(Value::String("C".into())));
    assert_eq!(prop(&e, 2, props::X), None);
}

#[test]
fn rollback_restores() {
    let mut e = bounce();
    e.begin().unwrap();
    assert_eq!(e.apply(&cmds(CREATE_DELETE)), Ok(vec![14]));
    assert_ne!(e.document(), &opened());
    e.rollback().unwrap();
    assert_eq!(e.document(), &opened());
    assert!(!e.can_undo());
}

#[test]
fn new_step_clears_redo() {
    let mut e = bounce();
    e.apply(&set_x(1)).unwrap();
    e.undo().unwrap();
    assert!(e.can_redo());
    e.apply(&set_x(2)).unwrap();
    assert!(!e.can_redo());
    assert_eq!(e.redo(), Ok(false));
}

#[test]
fn empty_commit_adds_no_step() {
    let mut e = bounce();
    e.apply(&set_x(1)).unwrap();
    e.undo().unwrap();
    e.begin().unwrap();
    e.commit().unwrap();
    assert!(!e.can_undo());
    assert!(e.can_redo());
    assert_eq!(e.apply(&[]), Ok(vec![]));
    assert!(!e.can_undo());
    assert!(e.can_redo());
}

#[test]
fn undo_and_redo_on_empty_history_return_false() {
    let mut e = bounce();
    assert!(!e.can_undo());
    assert!(!e.can_redo());
    assert_eq!(e.undo(), Ok(false));
    assert_eq!(e.redo(), Ok(false));
    assert_eq!(e.document(), &opened());
}

#[test]
fn history_keeps_200_steps() {
    let mut e = bounce();
    for x in 1..=201 {
        e.apply(&set_x(x)).unwrap();
    }
    for _ in 0..200 {
        assert_eq!(e.undo(), Ok(true));
    }
    assert_eq!(e.undo(), Ok(false));
    assert_eq!(prop(&e, 2, props::X), Some(Value::Float(1.0)));
    // Redo replays all 200 kept steps.
    for _ in 0..200 {
        assert_eq!(e.redo(), Ok(true));
    }
    assert_eq!(e.redo(), Ok(false));
    assert_eq!(prop(&e, 2, props::X), Some(Value::Float(201.0)));
}

#[test]
fn transaction_state_errors() {
    let mut e = bounce();
    assert_eq!(e.commit(), Err(EditError::NoTransaction));
    assert_eq!(e.rollback(), Err(EditError::NoTransaction));
    e.begin().unwrap();
    assert_eq!(e.begin(), Err(EditError::TransactionOpen));
    assert_eq!(e.undo(), Err(EditError::TransactionOpen));
    assert_eq!(e.redo(), Err(EditError::TransactionOpen));
    e.rollback().unwrap();
    assert_eq!(e.undo(), Ok(false));
}

#[test]
fn revision_counts_document_changes() {
    let mut e = bounce();
    let r0 = e.revision();
    e.apply(&set_x(1)).unwrap();
    assert_eq!(e.revision(), r0.wrapping_add(1));
    e.undo().unwrap();
    assert_eq!(e.revision(), r0.wrapping_add(2));
    e.redo().unwrap();
    assert_eq!(e.revision(), r0.wrapping_add(3));

    e.begin().unwrap();
    assert_eq!(e.revision(), r0.wrapping_add(3));
    assert!(
        e.apply(
            &set_x(99)
                .into_iter()
                .chain(cmds(r#"[{"op":"delete","id":99}]"#))
                .collect::<Vec<_>>()
        )
        .is_err()
    );
    assert_eq!(e.revision(), r0.wrapping_add(3));
    e.rollback().unwrap(); // empty
    assert_eq!(e.revision(), r0.wrapping_add(3));

    e.begin().unwrap();
    e.apply(&cmds(CREATE_DELETE)).unwrap();
    assert_eq!(e.revision(), r0.wrapping_add(4));
    e.rollback().unwrap();
    assert_eq!(e.revision(), r0.wrapping_add(5));

    e.undo().unwrap();
    assert_eq!(e.revision(), r0.wrapping_add(6));
    assert_eq!(e.undo(), Ok(false));
    assert_eq!(e.revision(), r0.wrapping_add(6));
}

#[test]
fn new_has_one_artboard() {
    let e = Editor::new();
    assert_eq!(e.document(), Editor::default().document());
    let [board] = e.document().objects.as_slice() else {
        panic!("expected one object");
    };
    assert_eq!(board.type_key, types::ARTBOARD);
    assert_eq!(board.id(), 1);
    assert_eq!(
        board.get(props::NAME),
        Some(&Value::String("Artboard".into()))
    );
    assert_eq!(board.get(props::WIDTH), Some(&Value::Float(400.0)));
    assert_eq!(board.get(props::HEIGHT), Some(&Value::Float(400.0)));
    assert!(!e.can_undo() && !e.can_redo());
}

#[test]
fn open_rejects_garbage() {
    let err = Editor::open(b"nope").unwrap_err();
    assert_eq!(err.code(), "badFile");
    assert_eq!(err.to_string(), "cannot open file: not a vbie file");
}
