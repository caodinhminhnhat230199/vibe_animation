#![allow(clippy::unwrap_used)]

use vbie_editor_core::{Editor, RasterRegion};
use vbie_raster::Pixmap;
use vbie_schema::{props, types};

fn artwork() -> Vec<u8> {
    let mut image = Pixmap::new(24, 12).unwrap();
    for y in 2..10 {
        for x in 2..9 {
            let at = (y * 24 + x) * 4;
            image.data_mut()[at..at + 4].copy_from_slice(&[255, 0, 0, 255]);
        }
        for x in 13..22 {
            let at = (y * 24 + x) * 4;
            image.data_mut()[at..at + 4].copy_from_slice(&[0, 0, 255, 255]);
        }
    }
    image.encode_png().unwrap()
}

#[test]
fn imports_named_layers_under_pivoted_bones_and_undoes_them_together() {
    let mut editor = Editor::new();
    let before = editor.document().clone();
    let polygons = [
        RasterRegion {
            name: "Head".into(),
            outline: vec![[0.0, 0.0], [0.5, 0.0], [0.5, 1.0], [0.0, 1.0]],
            pivot: Some([0.25, 0.5]),
            parent: None,
        },
        RasterRegion {
            name: "Tail".into(),
            outline: vec![[0.5, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 1.0]],
            pivot: Some([0.625, 0.5]),
            parent: Some(0),
        },
    ];
    editor.begin().unwrap();
    let result = editor
        .import_raster_parts(&artwork(), "Cat", [7.0, 9.0], &polygons)
        .unwrap();
    assert_eq!(result.parts.len(), 2);
    let head = &result.parts[0];
    let tail = &result.parts[1];
    let objects = &editor.document().objects;
    let find = |id| objects.iter().find(|object| object.id() == id).unwrap();
    assert_eq!(find(head.bone_id).parent_id(), Some(result.id));
    assert_eq!(find(tail.bone_id).parent_id(), Some(head.bone_id));
    assert_eq!(find(tail.image_id).parent_id(), Some(tail.bone_id));
    assert_eq!(
        find(head.image_id).get(props::WIDTH),
        Some(&vbie_format::Value::Float(7.0))
    );
    assert_eq!(
        find(head.image_id).get(props::HEIGHT),
        Some(&vbie_format::Value::Float(8.0))
    );
    assert_eq!(
        objects
            .iter()
            .filter(|o| o.type_key == types::IMAGE_ASSET)
            .count(),
        2
    );
    editor.commit().unwrap();
    assert!(editor.undo().unwrap());
    assert_eq!(editor.document(), &before);
}

#[test]
fn separates_disconnected_artwork_and_rejects_invalid_input_atomically() {
    let mut editor = Editor::new();
    assert_eq!(
        editor
            .import_raster_parts(&artwork(), "Parts", [0.0, 0.0], &[])
            .unwrap()
            .parts
            .len(),
        2
    );
    let before = editor.document().clone();
    assert!(
        editor
            .import_raster_parts(b"not an image", "Invalid", [0.0, 0.0], &[])
            .is_err()
    );
    assert_eq!(editor.document(), &before);
}

#[test]
fn trace_imports_named_color_groups_without_embedding_the_source() {
    let mut editor = Editor::new();
    let before = editor.document().clone();
    let (id, result) = editor
        .trace_raster(&artwork(), "Vector cat", [0.0, 0.0], 2)
        .unwrap();
    assert_eq!((result.width, result.height, result.paths), (24.0, 12.0, 2));
    let children: Vec<_> = editor
        .document()
        .objects
        .iter()
        .filter(|object| object.parent_id() == Some(id))
        .collect();
    for name in ["color-0000ff", "color-ff0000"] {
        assert!(children.iter().any(
            |object| object.get(props::NAME) == Some(&vbie_format::Value::String(name.into()))
        ));
    }
    assert_eq!(children.len(), 2);
    assert!(
        editor
            .document()
            .objects
            .iter()
            .all(|object| object.type_key != types::IMAGE_ASSET)
    );
    assert!(editor.undo().unwrap());
    assert_eq!(editor.document(), &before);
}

#[test]
fn strips_solid_border_background_for_outlined_regions_and_reports_dimensions() {
    let mut image = Pixmap::new(1000, 500).unwrap();
    for pixel in image.data_mut().as_chunks_mut::<4>().0 {
        *pixel = [240, 230, 255, 255];
    }
    for y in 120..380 {
        for x in 300..700 {
            let at = (y * 1000 + x) * 4;
            image.data_mut()[at..at + 4].copy_from_slice(&[220, 40, 80, 255]);
        }
    }
    let png = image.encode_png().unwrap();
    let mut editor = Editor::new();
    let imported = editor
        .import_raster_parts(
            &png,
            "Kitsune",
            [0.0, 0.0],
            &[RasterRegion {
                name: "Body".into(),
                outline: vec![[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]],
                pivot: Some([0.5, 0.5]),
                parent: None,
            }],
        )
        .unwrap();
    assert_eq!((imported.width, imported.height), (768, 384));
    let asset = editor
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == types::IMAGE_ASSET)
        .unwrap();
    let Some(vbie_format::Value::Bytes(bytes)) = asset.get(props::BYTES) else {
        panic!("missing PNG asset bytes");
    };
    let decoded = vbie_raster::decode_image(vbie_draw::ImageMime::Png, bytes, 1024 * 1024).unwrap();
    assert!(decoded.width() < 350 && decoded.height() < 250);
    assert_eq!(
        [
            decoded.pixels()[0].red(),
            decoded.pixels()[0].green(),
            decoded.pixels()[0].blue(),
            decoded.pixels()[0].alpha(),
        ],
        [220, 40, 80, 255]
    );
}
