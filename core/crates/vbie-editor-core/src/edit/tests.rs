use super::*;
use crate::command::parse_commands;
use crate::resolve::resolve;
use std::collections::BTreeSet;
use vbie_format::{from_bytes, write_json};
use vbie_schema::types;

fn doc(text: &str) -> EditDocument {
    EditDocument::new(from_bytes(text.as_bytes()).unwrap().0)
}
fn bounce() -> EditDocument {
    doc(include_str!("../../../../../fixtures/bounce.vbie.json"))
}
fn groups() -> EditDocument {
    doc(include_str!("../../../../../fixtures/groups.vbie.json"))
}
fn kitchen_sink() -> EditDocument {
    doc(include_str!(
        "../../../../../fixtures/kitchen-sink.vbie.json"
    ))
}

fn ids(d: &EditDocument) -> BTreeSet<u32> {
    d.document().objects.iter().map(Object::id).collect()
}

/// Every id of `d` and `other` has its flat position (or none) in `d`'s index.
fn assert_indexed(d: &EditDocument, other: &EditDocument) {
    for id in ids(d).union(&ids(other)) {
        let flat = d.document().objects.iter().position(|o| o.id() == *id);
        assert_eq!(d.position(*id), flat, "position of {id}");
    }
}

/// Resolve + apply, revert back to `before` exactly, then re-apply the opposite step.
/// Returns the applied document, the created ids and the undo records.
fn reverts_exactly(before: &EditDocument, json: &str) -> (EditDocument, Vec<u32>, Vec<Undo>) {
    let cmds = parse_commands(&format!("[{json}]")).unwrap();
    let mut d = before.clone();
    let mut created = Vec::new();
    let r = resolve(&d, &cmds[0]).unwrap();
    let undo = apply(&mut d, r, &mut created);
    let after = d.clone();
    assert_indexed(&d, before);

    let redo = revert_step(&mut d, undo.clone());
    assert_eq!(d.document(), before.document(), "undo of {json}");
    assert_eq!(write_json(d.document()), write_json(before.document()));
    assert_indexed(&d, &after);

    revert_step(&mut d, redo);
    assert_eq!(d.document(), after.document(), "redo of {json}");
    assert_indexed(&d, before);
    (after, created, undo)
}

fn round_trip(before: &EditDocument, json: &str) -> (EditDocument, Vec<u32>, Vec<Undo>) {
    let out = reverts_exactly(before, json);
    assert_ne!(
        out.0.document(),
        before.document(),
        "{json} changed nothing"
    );
    out
}

fn removed(before: &EditDocument, after: &EditDocument) -> Vec<u32> {
    ids(before).difference(&ids(after)).copied().collect()
}

fn key_index(d: &EditDocument, id: u32, key: u16) -> Option<usize> {
    d.get(id)?.properties.iter().position(|p| p.key == key)
}

#[test]
fn create_appends_with_next_id() {
    let d = bounce();
    let (after, created, _) = round_trip(
        &d,
        r#"{"op":"create","object":{"type":"Shape","parentId":1,"props":{"name":"New","x":5}}}"#,
    );
    assert_eq!(created, [14]);
    assert_eq!(after.document().objects.last().map(Object::id), Some(14));
    assert_eq!(after.children(Some(1)), [2, 14]);
}

#[test]
fn create_at_index_inserts_before_that_sibling() {
    let d = groups();
    let (after, created, _) = round_trip(
        &d,
        r#"{"op":"create","object":{"type":"Shape","parentId":1},"index":1}"#,
    );
    assert_eq!(created, [41]);
    assert_eq!(after.children(Some(1)), [2, 41, 8, 17, 22, 26]);
    assert_eq!(after.position(41), Some(7));
}

#[test]
fn delete_cascades_descendants_and_required_refs() {
    let d = groups();
    let (after, created, _) = round_trip(&d, r#"{"op":"delete","id":2}"#);
    assert!(created.is_empty());
    assert_eq!(removed(&d, &after), [2, 3, 4, 5, 6, 7, 32, 33, 34]);
    assert_eq!(after.document().objects.len(), 31);
    let (after, _, _) = round_trip(&d, r#"{"op":"delete","id":27}"#);
    assert_eq!(removed(&d, &after), [27, 28, 29, 30, 38, 39, 40]);
}

#[test]
fn delete_unsets_optional_refs() {
    let d = bounce();
    let interp = vbie_schema::prop_by_name("interp").unwrap().key;
    assert!(d.get(9).unwrap().get(interp).is_some());
    let (after, _, _) = round_trip(&d, r#"{"op":"delete","id":7}"#);
    assert_eq!(after.get(9).unwrap().get(interp), None);
    assert_eq!(after.document().objects.len(), 12);
}

#[test]
fn set_replaces_in_place_and_new_keys_append() {
    let d = bounce();
    let (after, _, undo) = round_trip(&d, r#"{"op":"set","id":2,"key":"y","value":50}"#);
    assert_eq!(key_index(&after, 2, props::Y), key_index(&d, 2, props::Y));
    assert_eq!(
        after.get(2).unwrap().get(props::Y),
        Some(&Value::Float(50.0))
    );
    assert_eq!(undo[0].prop_key(), Some((2, props::Y)));

    let (after, _, _) = round_trip(&d, r#"{"op":"set","id":2,"key":"opacity","value":0.5}"#);
    let last = after.get(2).unwrap().properties.last().unwrap();
    assert_eq!(
        (last.key, &last.value),
        (props::OPACITY, &Value::Float(0.5))
    );

    let (after, _, _) = round_trip(&d, r#"{"op":"unset","id":2,"key":"name"}"#);
    assert_eq!(after.get(2).unwrap().get(props::NAME), None);
}

#[test]
fn move_reparents_and_reorders() {
    let d = groups();
    let (after, _, undo) = round_trip(&d, r#"{"op":"move","id":13,"parentId":1,"index":0}"#);
    assert_eq!(after.children(Some(1)), [13, 2, 8, 17, 22, 26]);
    assert_eq!(after.children(Some(8)), [9]);
    assert_eq!(
        undo.iter().map(Undo::prop_key).collect::<Vec<_>>(),
        [None, None]
    );

    let (after, _, _) = round_trip(&d, r#"{"op":"move","id":9,"parentId":8,"index":1}"#);
    assert_eq!(after.children(Some(8)), [13, 9]);
}

#[test]
fn every_object_round_trips_on_kitchen_sink() {
    let d = kitchen_sink();
    for o in &d.document().objects {
        let id = o.id();
        round_trip(&d, &format!(r#"{{"op":"delete","id":{id}}}"#));
        if [types::GROUP, types::SHAPE, types::IMAGE].contains(&o.type_key) {
            let (set, _, _) = round_trip(
                &d,
                &format!(r#"{{"op":"set","id":{id},"key":"x","value":1.5}}"#),
            );
            round_trip(&set, &format!(r#"{{"op":"unset","id":{id},"key":"x"}}"#));
            let mv = format!(r#"{{"op":"move","id":{id},"parentId":1,"index":0}}"#);
            if d.children(Some(1)).first() == Some(&id) {
                reverts_exactly(&d, &mv);
            } else {
                round_trip(&d, &mv);
            }
        }
    }
}
