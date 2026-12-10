use super::*;
use vbie_format::from_bytes;

fn assert_indexed(d: &EditDocument) {
    for (i, o) in d.document().objects.iter().enumerate() {
        assert_eq!(d.position(o.id()), Some(i), "position of {}", o.id());
    }
}

#[test]
fn index_stays_consistent_after_remove_then_insert() {
    let text = include_str!("../../../../fixtures/bounce.vbie.json");
    let mut d = EditDocument::new(from_bytes(text.as_bytes()).unwrap().0);
    let shape = d.remove(1).unwrap();
    assert_eq!(d.position(2), None);
    d.insert(8, shape);
    assert_eq!(d.position(2), Some(8));
    assert_indexed(&d);
    let artboard = d.remove(0).unwrap();
    d.insert(99, artboard); // clamped to the end
    assert_eq!(d.position(1), Some(12));
    assert_indexed(&d);
}

#[test]
fn ancestors_are_nearest_first() {
    let text = include_str!("../../../../fixtures/groups.vbie.json");
    let d = EditDocument::new(from_bytes(text.as_bytes()).unwrap().0);
    for o in &d.document().objects {
        let up: Vec<u32> = d.ancestors(o.id()).map(Object::id).collect();
        let mut expected = Vec::new();
        let mut at = o.parent_id();
        while let Some(p) = at {
            expected.push(p);
            at = d.get(p).and_then(Object::parent_id);
        }
        assert_eq!(up, expected, "ancestors of {}", o.id());
    }
    assert_eq!(d.ancestors(999).count(), 0);
}

// Out of range is a bug in an inverse record: debug builds stop, release builds no-op.
#[test]
#[cfg_attr(debug_assertions, should_panic(expected = "out of range"))]
fn remove_out_of_range_does_not_panic_in_release() {
    let text = include_str!("../../../../fixtures/bounce.vbie.json");
    let mut d = EditDocument::new(from_bytes(text.as_bytes()).unwrap().0);
    let before = d.document().clone();
    assert!(d.remove(99).is_none());
    assert_eq!(d.document(), &before);
}
