#![allow(clippy::unwrap_used)]

use vbie_editor_core::Editor;
use vbie_format::Value;
use vbie_raster::Pixmap;
use vbie_schema::{props, types};

fn png(w: u32, h: u32) -> Vec<u8> {
    Pixmap::new(w, h).unwrap().encode_png().unwrap()
}

fn floats(editor: &Editor, id: u32) -> [f32; 4] {
    let object = editor
        .document()
        .objects
        .iter()
        .find(|o| o.id() == id)
        .unwrap();
    assert_eq!(object.type_key, types::IMAGE);
    [props::X, props::Y, props::WIDTH, props::HEIGHT].map(|key| match object.get(key) {
        Some(Value::Float(v)) => *v,
        other => panic!("{key}: {other:?}"),
    })
}

#[test]
fn a_picture_keeps_its_size_and_bytes_and_undoes_as_one_step() {
    let mut editor = Editor::new();
    let before = editor.document().clone();
    let board = editor.document().objects[0].clone();
    let [w, h] = [props::WIDTH, props::HEIGHT].map(|key| match board.get(key) {
        Some(Value::Float(v)) => *v,
        other => panic!("{other:?}"),
    });
    let bytes = png(40, 20);
    let id = editor.import_image(&bytes, "Logo", None).unwrap();
    assert_eq!(floats(&editor, id), [w / 2.0, h / 2.0, 40.0, 20.0]);
    let asset = editor
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == types::IMAGE_ASSET)
        .unwrap();
    assert_eq!(asset.get(props::BYTES), Some(&Value::Bytes(bytes)));
    editor.undo().unwrap();
    assert_eq!(editor.document(), &before);

    let id = editor
        .import_image(&png(40, 20), "Logo", Some([10.0, 15.0]))
        .unwrap();
    assert_eq!(floats(&editor, id)[..2], [10.0, 15.0]);
}

#[test]
fn a_picture_larger_than_the_artboard_is_shown_scaled_to_fit() {
    let mut editor = Editor::new();
    let [_, _, w, h] = {
        let id = editor.import_image(&png(2000, 1000), "Wide", None).unwrap();
        floats(&editor, id)
    };
    assert!((w / h - 2.0).abs() < 1e-3);
    let board = &editor.document().objects[0];
    assert_eq!(board.get(props::WIDTH), Some(&Value::Float(w)));
}

#[test]
fn bad_input_changes_nothing() {
    let mut editor = Editor::new();
    let before = editor.document().clone();
    let mut damaged = png(8, 8);
    damaged.truncate(20);
    for (bytes, center) in [
        (b"GIF89a".to_vec(), None),
        (damaged, None),
        (vec![0; 4 * 1024 * 1024 + 1], None),
        (png(3000, 3000), None),
        (png(8, 8), Some([f32::NAN, 0.0])),
    ] {
        assert!(editor.import_image(&bytes, "Bad", center).is_err());
        assert_eq!(editor.document(), &before);
    }
}

#[test]
fn a_document_holds_eight_mebibytes_of_pictures() {
    let mut editor = Editor::new();
    // Trailing bytes are legal after IEND, so a small picture can weigh as much as a big one.
    let mut heavy = png(8, 8);
    heavy.resize(3 * 1024 * 1024, 0);
    editor.import_image(&heavy, "1", None).unwrap();
    editor.import_image(&heavy, "2", None).unwrap();
    let error = editor.import_image(&heavy, "3", None).unwrap_err();
    assert!(error.to_string().contains("8 MiB"), "{error}");
}

#[test]
fn a_side_over_the_runtime_limit_is_refused() {
    let mut editor = Editor::new();
    assert!(editor.import_image(&png(4096, 1), "Edge", None).is_ok());
    assert!(editor.import_image(&png(4097, 1), "Long", None).is_err());
}
