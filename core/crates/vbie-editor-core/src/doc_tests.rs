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
    let shape = d.remove(1);
    assert_eq!(d.position(2), None);
    d.insert(8, shape);
    assert_eq!(d.position(2), Some(8));
    assert_indexed(&d);
    let artboard = d.remove(0);
    d.insert(99, artboard); // clamped to the end
    assert_eq!(d.position(1), Some(12));
    assert_indexed(&d);
}
