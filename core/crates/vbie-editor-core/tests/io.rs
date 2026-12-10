#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::json;
use vbie_editor_core::{EditError, Editor, parse_commands};
use vbie_format::read_json;

const BOUNCE: &str = include_str!("../../../../fixtures/bounce.vbie.json");

fn bounce() -> Editor {
    Editor::open(BOUNCE.as_bytes()).unwrap()
}

fn block() -> serde_json::Value {
    json!({"version":1,"selection":[2],"view":{"x":0,"y":0,"zoom":1}})
}

#[test]
fn save_json_without_block_is_canonical() {
    assert_eq!(bounce().save_json(), BOUNCE);
}

#[test]
fn editor_block_round_trips() {
    let mut e = bounce();
    assert_eq!(e.editor_block(), None);
    e.set_editor_block(block()).unwrap();
    let text = e.save_json();
    assert!(text.ends_with(
        "  ],\n  \"editor\": {\"selection\":[2],\"version\":1,\"view\":{\"x\":0,\"y\":0,\"zoom\":1}}\n}\n"
    ));
    let reopened = Editor::open(text.as_bytes()).unwrap();
    assert_eq!(reopened.editor_block(), Some(&block()));
    assert_eq!(reopened.document(), e.document());
}

#[test]
fn saved_json_loads_in_runtime() {
    let mut e = bounce();
    e.set_editor_block(block()).unwrap();
    let text = e.save_json();
    assert!(vbie_runtime::File::from_bytes(text.as_bytes()).is_ok());
    let (doc, report) = read_json(text.as_bytes()).unwrap();
    assert_eq!(&doc, e.document());
    assert_eq!(report.unknown_properties, 0);
}

#[test]
fn non_object_editor_block_is_ignored_on_open() {
    let text = BOUNCE.replacen(
        "\"format\": \"vbie\",",
        "\"format\": \"vbie\", \"editor\": 5,",
        1,
    );
    let mut e = Editor::open(text.as_bytes()).unwrap();
    assert_eq!(e.editor_block(), None);
    let err = e.set_editor_block(json!([1])).unwrap_err();
    assert_eq!(err, EditError::BadEditorBlock);
    assert_eq!(err.code(), "badEditorBlock");
}

#[test]
fn binary_export_reopens_equal() {
    let mut e = bounce();
    e.set_editor_block(block()).unwrap();
    let back = Editor::open(&e.export_binary()).unwrap();
    assert_eq!(back.document(), e.document());
    assert_eq!(back.editor_block(), None);

    let mut empty = Editor::new();
    empty
        .apply(&parse_commands(r#"[{"op":"delete","id":1}]"#).unwrap())
        .unwrap();
    assert!(empty.document().objects.is_empty());
    empty.set_editor_block(json!({"version":1})).unwrap();
    let text = empty.save_json();
    assert!(
        text.ends_with("\"objects\": [],\n  \"editor\": {\"version\":1}\n}\n"),
        "{text}"
    );
    let reopened = Editor::open(text.as_bytes()).unwrap();
    assert_eq!(reopened.editor_block(), Some(&json!({"version":1})));
}
