use super::*;
use vbie_format::{Document, Property, Version};

#[test]
fn parentless_object_moves_in_artboard_space() {
    // Unreachable through `open`/commands (parentId is required), but no parent = identity.
    let shape = Object {
        type_key: types::SHAPE,
        properties: vec![Property {
            key: props::ID,
            value: Value::Id(2),
        }],
    };
    let doc = EditDocument::new(Document {
        min_runtime: Version { major: 1, minor: 0 },
        objects: vec![shape],
    });
    let out = expand(&doc, &[], &[2], [1.0, 0.0, 0.0, 1.0, 10.0, 0.0]).unwrap();
    let put = Resolved::Put {
        id: 2,
        key: props::X,
        value: Some(Value::Float(10.0)),
    };
    assert_eq!(out, [put]);
}
