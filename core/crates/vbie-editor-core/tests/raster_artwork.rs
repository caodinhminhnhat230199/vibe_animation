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
    let inside = decoded.pixels()[5 * decoded.width() as usize + 5];
    assert_eq!(
        [inside.red(), inside.green(), inside.blue(), inside.alpha()],
        [220, 40, 80, 255]
    );
    // The corner pixel is only partly covered after downscaling: it keeps the body color, none of the background.
    let corner = decoded.pixels()[0].demultiply();
    assert!(decoded.pixels()[0].alpha() < 255);
    assert!(
        [corner.red(), corner.green(), corner.blue()]
            .iter()
            .zip([220u8, 40, 80])
            .all(|(&a, b)| a.abs_diff(b) <= 2),
        "corner {:?}",
        [corner.red(), corner.green(), corner.blue()]
    );
}

#[test]
fn reference_analysis_reports_dominant_colors_and_connected_bounds_without_editing() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let mut editor = Editor::new();
    let before = editor.document().clone();
    let ToolResult::Json(report) = call_reference_tool(
        &mut editor,
        "analyze_reference",
        &json!({"colors": 2}),
        &artwork(),
    )
    .unwrap() else {
        panic!("expected an analysis report");
    };
    assert_eq!(
        report,
        json!({
            "width": 24, "height": 12,
            "flatArt": true,
            "palette": [{"color":"#0000FF","pixels":72}, {"color":"#FF0000","pixels":56}],
            "regions": [
                {"color":"#0000FF","pixels":72,"bounds":[13,2,9,8]},
                {"color":"#FF0000","pixels":56,"bounds":[2,2,7,8]}
            ],
            "totalRegions": 2
        })
    );
    assert_eq!(editor.document(), &before);
    assert!(!editor.undo().unwrap());
}

#[test]
fn reference_analysis_caps_region_output_and_preserves_color_counts() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let side = 512;
    let mut image = Pixmap::new(side, side).unwrap();
    for (i, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        if (i / side as usize + i % side as usize).is_multiple_of(2) {
            *pixel = [255, 0, 0, 255];
        }
    }
    let mut editor = Editor::new();
    let ToolResult::Json(report) = call_reference_tool(
        &mut editor,
        "analyze_reference",
        &json!({}),
        &image.encode_png().unwrap(),
    )
    .unwrap() else {
        panic!("expected an analysis report");
    };
    assert_eq!(report["totalRegions"], 131_072);
    assert_eq!(
        report["palette"],
        json!([{"color":"#FF0000","pixels":131072}])
    );
    let regions = report["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 32);
    assert_eq!(regions[0]["bounds"], json!([0, 0, 1, 1]));
    assert_eq!(regions[31]["bounds"], json!([62, 0, 1, 1]));
}

#[test]
fn reference_analysis_can_measure_a_solid_color_swatch() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let mut image = Pixmap::new(4, 4).unwrap();
    for pixel in image.data_mut().as_chunks_mut::<4>().0 {
        *pixel = [255, 122, 51, 255];
    }
    let ToolResult::Json(report) = call_reference_tool(
        &mut Editor::new(),
        "analyze_reference",
        &json!({}),
        &image.encode_png().unwrap(),
    )
    .unwrap() else {
        panic!("expected an analysis report");
    };
    assert_eq!(report["palette"], json!([{"color":"#FF7A33","pixels":16}]));
    assert_eq!(report["regions"][0]["bounds"], json!([0, 0, 4, 4]));
}

#[test]
fn reference_trace_draws_padlock_curves_with_five_times_fewer_vertices() {
    use serde_json::json;
    use vbie_editor_core::tools::call_reference_tool;

    for bytes in [
        include_bytes!("../../../../docs/agent-v3/lock-closed.png").as_slice(),
        include_bytes!("../../../../docs/agent-v3/lock-open.png").as_slice(),
    ] {
        let mut legacy = Editor::new();
        legacy.trace_raster(bytes, "Lock", [0.0, 0.0], 8).unwrap();
        let count = |editor: &Editor| {
            editor
                .document()
                .objects
                .iter()
                .filter(|object| object.type_key == types::VERTEX)
                .count()
        };
        let before = count(&legacy);
        let mut editor = Editor::new();
        let original = editor.document().clone();
        call_reference_tool(
            &mut editor,
            "trace_reference",
            &json!({"name":"Lock"}),
            bytes,
        )
        .unwrap();
        let reduced = count(&editor);
        assert!(
            reduced * 5 <= before,
            "expected 5x reduction: {before} to {reduced}"
        );
        assert!(editor.document().objects.iter().any(|object| {
            object.type_key == types::VERTEX && [props::IN_X, props::IN_Y, props::OUT_X, props::OUT_Y]
                .iter().any(|&key| matches!(object.get(key), Some(vbie_format::Value::Float(value)) if *value != 0.0))
        }));
        assert!(editor.undo().unwrap());
        assert_eq!(editor.document(), &original);
    }
}

#[test]
fn curved_reference_trace_keeps_tiny_holes_and_a_covered_color_seam() {
    use serde_json::json;
    use vbie_editor_core::tools::call_reference_tool;

    let mut image = Pixmap::new(64, 32).unwrap();
    for y in 4..28 {
        let seam = 30 + ((y - 12_i32).pow(2) / 32);
        for x in 4..60 {
            // A 3x3 transparent hole stays open; holes under about 2 px close under the seam seal.
            if (13..16).contains(&x) && (15..18).contains(&y) {
                continue;
            }
            let at = ((y * 64 + x) * 4) as usize;
            let color = if x < seam {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            };
            image.data_mut()[at..at + 4].copy_from_slice(&color);
        }
    }
    let mut editor = Editor::new();
    call_reference_tool(
        &mut editor,
        "trace_reference",
        &json!({"name":"Bands","colors":2}),
        &image.encode_png().unwrap(),
    )
    .unwrap();
    let frame = Pixmap::decode_png(&editor.render_frame(None, 0.0, 400, 400).unwrap()).unwrap();
    let pixel = |x: usize, y: usize| frame.data().as_chunks::<4>().0[y * 400 + x];
    assert_eq!(pixel(14, 16), [0, 0, 0, 0]);
    assert_eq!(pixel(16, 16), [255, 0, 0, 255]);
    assert_eq!(pixel(51, 16), [0, 0, 255, 255]);
    for y in 6..26 {
        for x in 25..44 {
            assert!(
                pixel(x, y)[3] >= 128,
                "transparent seam at ({x}, {y}): {:?}",
                pixel(x, y)
            );
        }
    }
}

#[test]
fn tracing_merges_selected_swatches_into_one_named_group_with_a_stable_pivot() {
    use serde_json::json;
    use vbie_editor_core::tools::call_reference_tool;

    let mut editor = Editor::new();
    let before = editor.document().clone();
    call_reference_tool(
        &mut editor,
        "trace_reference",
        &json!({
            "name": "Icon", "colors": 2,
            "parts": [{"name":"Body","colors":["#FF0000","#0000FF"],"pivot":[0.5,0.75]}]
        }),
        &artwork(),
    )
    .unwrap();
    let objects = &editor.document().objects;
    let group = objects
        .iter()
        .find(|object| object.get(props::NAME) == Some(&vbie_format::Value::String("Body".into())))
        .unwrap();
    for (axis, expected) in [
        (props::ORIGIN_X, 12.0),
        (props::ORIGIN_Y, 9.0),
        (props::X, 12.0),
        (props::Y, 9.0),
    ] {
        assert_eq!(group.get(axis), Some(&vbie_format::Value::Float(expected)));
    }
    assert_eq!(
        objects
            .iter()
            .filter(
                |object| object.type_key == types::SHAPE && object.parent_id() == Some(group.id())
            )
            .count(),
        2
    );
    assert!(editor.undo().unwrap());
    assert_eq!(editor.document(), &before);
}

#[test]
fn reference_analysis_compares_named_parts_across_two_states() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let mut editor = Editor::new();
    let ToolResult::Json(before) = call_reference_tool(
        &mut editor,
        "analyze_reference",
        &json!({"colors":2}),
        &artwork(),
    )
    .unwrap() else {
        panic!("expected analysis");
    };
    let mut after = Pixmap::new(24, 12).unwrap();
    for y in 2..10 {
        for x in 6..13 {
            after.data_mut().as_chunks_mut::<4>().0[y * 24 + x] = [255, 0, 0, 255];
        }
        for x in 13..22 {
            after.data_mut().as_chunks_mut::<4>().0[y * 24 + x] = [0, 0, 255, 255];
        }
    }
    let ToolResult::Json(report) = call_reference_tool(
        &mut editor,
        "analyze_reference",
        &json!({"colors":2,"compareTo":before,"parts":[
            {"name":"Shackle","colors":["#FF0000"]},
            {"name":"Body","colors":["#0000FF"]}
        ]}),
        &after.encode_png().unwrap(),
    )
    .unwrap() else {
        panic!("expected comparison");
    };
    assert_eq!(
        report["changes"],
        json!([
            {"name":"Shackle","status":"changed","before":[2.0/24.0,2.0/12.0,7.0/24.0,8.0/12.0],"after":[6.0/24.0,2.0/12.0,7.0/24.0,8.0/12.0]},
            {"name":"Body","status":"unchanged","before":[13.0/24.0,2.0/12.0,9.0/24.0,8.0/12.0],"after":[13.0/24.0,2.0/12.0,9.0/24.0,8.0/12.0]}
        ])
    );
}

#[test]
fn padlock_reference_comparison_distinguishes_the_shackle_from_the_body() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let mut editor = Editor::new();
    let closed = include_bytes!("../../../../docs/agent-v3/lock-closed.png");
    let open = include_bytes!("../../../../docs/agent-v3/lock-open.png");
    let ToolResult::Json(baseline) = call_reference_tool(
        &mut editor,
        "analyze_reference",
        &json!({"colors":16}),
        closed,
    )
    .unwrap() else {
        panic!("expected analysis");
    };
    let ToolResult::Json(report) = call_reference_tool(
        &mut editor,
        "analyze_reference",
        &json!({"colors":16,"compareTo":baseline,"parts":[
            // Swatches of the first image only: the open image quantizes to nearby colors.
            {"name":"Shackle","colors":["#7D78AA","#CAC9E2"]},
            {"name":"Body","colors":["#FC7F41","#FD7532"]}
        ]}),
        open,
    )
    .unwrap() else {
        panic!("expected comparison");
    };
    assert_eq!(report["changes"][0]["status"], "changed");
    assert_eq!(report["changes"][1]["status"], "unchanged");
}

#[test]
fn trace_can_name_two_disconnected_regions_of_the_same_swatch() {
    use serde_json::json;
    use vbie_editor_core::tools::call_reference_tool;
    let mut image = Pixmap::new(24, 12).unwrap();
    for y in 2..10 {
        for x in (2..9).chain(13..22) {
            image.data_mut().as_chunks_mut::<4>().0[y * 24 + x] = [255, 0, 0, 255];
        }
    }
    let mut editor = Editor::new();
    call_reference_tool(
        &mut editor,
        "trace_reference",
        &json!({
            "name":"Icon",
            "parts":[
                {"name":"Left","colors":["#FF0000"],"within":[0.0,0.0,0.5,1.0]},
                {"name":"Right","colors":["#FF0000"],"within":[0.5,0.0,0.5,1.0]}
            ]
        }),
        &image.encode_png().unwrap(),
    )
    .unwrap();
    let objects = &editor.document().objects;
    for name in ["Left", "Right"] {
        let group = objects
            .iter()
            .find(|object| {
                object.get(props::NAME) == Some(&vbie_format::Value::String(name.into()))
            })
            .unwrap();
        assert_eq!(
            objects
                .iter()
                .filter(|object| object.type_key == types::SHAPE
                    && object.parent_id() == Some(group.id()))
                .count(),
            1
        );
    }
}

#[test]
fn curved_trace_and_analysis_stay_bounded_on_noise() {
    use serde_json::json;
    use std::time::{Duration, Instant};
    use vbie_editor_core::tools::call_reference_tool;

    // 512 x 512 pixels of 16 colors in a fixed pseudo-random pattern: the most contours per pixel.
    let mut image = Pixmap::new(512, 512).unwrap();
    let mut seed = 0x2545_f491_u32;
    for px in image.data_mut().as_chunks_mut::<4>().0 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let c = (seed >> 28) as u8;
        px.copy_from_slice(&[c * 16, 255 - c * 16, c.wrapping_mul(37), 255]);
    }
    let bytes = image.encode_png().unwrap();
    let mut editor = Editor::new();
    let before = editor.document().clone();
    let start = Instant::now();
    let traced = call_reference_tool(
        &mut editor,
        "trace_reference",
        &json!({"name": "Noise", "colors": 16}),
        &bytes,
    );
    let analysis = call_reference_tool(
        &mut editor,
        "analyze_reference",
        &json!({"colors": 16}),
        &bytes,
    );
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_secs(if cfg!(debug_assertions) { 20 } else { 4 }),
        "took {elapsed:?}"
    );
    if traced.is_err() {
        assert_eq!(
            editor.document(),
            &before,
            "a refused trace leaves the document unchanged"
        );
    }
    assert!(analysis.is_ok());
}

/// The PNG of the first imported part, decoded.
fn first_part(editor: &Editor) -> Pixmap {
    let asset = editor
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == types::IMAGE_ASSET)
        .unwrap();
    let Some(vbie_format::Value::Bytes(bytes)) = asset.get(props::BYTES) else {
        panic!("missing PNG asset bytes");
    };
    vbie_raster::decode_image(vbie_draw::ImageMime::Png, bytes, 1024 * 1024).unwrap()
}

#[test]
fn imported_parts_get_soft_edges_without_a_background_fringe() {
    // A red square on white whose right column is anti-aliased: half red, half white.
    let mut image = Pixmap::new(40, 40).unwrap();
    for (index, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (index % 40, index / 40);
        *pixel = match (x, (10..30).contains(&y)) {
            (10..20, true) => [255, 0, 0, 255],
            (20, true) => [255, 128, 128, 255],
            _ => [255, 255, 255, 255],
        };
    }
    let mut editor = Editor::new();
    editor
        .import_raster_parts(&image.encode_png().unwrap(), "Square", [0.0, 0.0], &[])
        .unwrap();
    let part = first_part(&editor);
    assert_eq!((part.width(), part.height()), (11, 20));
    let solid = part.pixels()[5 * 11 + 4];
    assert_eq!(
        [solid.red(), solid.green(), solid.blue(), solid.alpha()],
        [255, 0, 0, 255]
    );
    // The edge keeps half its coverage and none of the white: premultiplied red equals its alpha.
    let edge = part.pixels()[5 * 11 + 10];
    assert!(
        (126..=129).contains(&edge.alpha()),
        "edge alpha {}",
        edge.alpha()
    );
    assert!(
        edge.red().abs_diff(edge.alpha()) <= 1 && edge.green() <= 1 && edge.blue() <= 1,
        "edge {:?}",
        [edge.red(), edge.green(), edge.blue(), edge.alpha()]
    );
}

#[test]
fn downscaled_sources_average_their_pixels() {
    // Alternating red and blue columns on white at twice the 768 px import size: each kept pixel covers one of each.
    let mut image = Pixmap::new(1536, 16).unwrap();
    for (index, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (index % 1536, index / 1536);
        *pixel = match ((4..12).contains(&y), x % 2) {
            (false, _) => [255, 255, 255, 255],
            (true, 0) => [255, 0, 0, 255],
            (true, _) => [0, 0, 255, 255],
        };
    }
    let mut editor = Editor::new();
    editor
        .import_raster_parts(
            &image.encode_png().unwrap(),
            "Stripes",
            [0.0, 0.0],
            &[RasterRegion {
                name: "All".into(),
                outline: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                pivot: None,
                parent: None,
            }],
        )
        .unwrap();
    let part = first_part(&editor);
    assert_eq!((part.width(), part.height()), (768, 4));
    let pixel = part.pixels()[768 + 10];
    assert_eq!(
        [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()],
        [128, 0, 128, 255]
    );
}

/// Every imported part as (name, x, y, pixmap): the image's offset from the group, decoded.
fn parts_of(editor: &Editor) -> Vec<(String, Pixmap)> {
    let objects = &editor.document().objects;
    objects
        .iter()
        .filter(|o| o.type_key == types::IMAGE)
        .map(|image| {
            let Some(vbie_format::Value::Id(asset)) = image.get(props::ASSET_ID) else {
                panic!("asset id")
            };
            let asset = objects.iter().find(|o| o.id() == *asset).unwrap();
            let Some(vbie_format::Value::Bytes(bytes)) = asset.get(props::BYTES) else {
                panic!("bytes")
            };
            let Some(vbie_format::Value::String(name)) = image.get(props::NAME) else {
                panic!("name")
            };
            (
                name.clone(),
                vbie_raster::decode_image(vbie_draw::ImageMime::Png, bytes, 1024 * 1024).unwrap(),
            )
        })
        .collect()
}

fn opaque(image: &Pixmap) -> usize {
    image
        .pixels()
        .iter()
        .filter(|pixel| pixel.alpha() > 0)
        .count()
}

/// A red body (x 4..36) with a blue arm drawn over it (x 24..36, y 8..14), on white, 40 × 20.
fn body_and_arm() -> Vec<u8> {
    let mut image = Pixmap::new(40, 20).unwrap();
    for (index, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (index % 40, index / 40);
        *pixel = match (x, y) {
            (24..36, 8..14) => [0, 0, 255, 255],
            (4..36, 4..16) => [255, 0, 0, 255],
            _ => [255, 255, 255, 255],
        };
    }
    image.encode_png().unwrap()
}

#[test]
fn overlapping_outlines_give_each_pixel_to_one_part_and_gaps_to_the_nearest() {
    // The body's outline also covers the arm, and neither outline covers columns 20..22: before, the arm was
    // duplicated into the body and those columns were lost.
    let at = |x: f32, y: f32| [x / 40.0, y / 20.0];
    let mut editor = Editor::new();
    editor
        .import_raster_parts(
            &body_and_arm(),
            "Doll",
            [0.0, 0.0],
            &[
                RasterRegion {
                    name: "Body".into(),
                    outline: vec![at(0.0, 0.0), at(20.0, 0.0), at(20.0, 20.0), at(0.0, 20.0)],
                    pivot: Some(at(20.0, 10.0)),
                    parent: None,
                },
                RasterRegion {
                    name: "Right".into(),
                    outline: vec![at(22.0, 0.0), at(40.0, 0.0), at(40.0, 20.0), at(22.0, 20.0)],
                    pivot: Some(at(22.0, 10.0)),
                    parent: Some(0),
                },
            ],
        )
        .unwrap();
    let parts = parts_of(&editor);
    let (body, right) = (&parts[0].1, &parts[1].1);
    let count = |image: &Pixmap, rgb: [u8; 3]| {
        image
            .pixels()
            .iter()
            .filter(|p| p.alpha() == 255 && [p.red(), p.green(), p.blue()] == rgb)
            .count()
    };
    assert_eq!(
        count(right, [0, 0, 255]),
        72,
        "the arm stays whole in its own part"
    );
    assert_eq!(
        count(body, [0, 0, 255]),
        0,
        "the arm is not duplicated into the body"
    );
    // Columns 20 and 21 belong to no outline: column 20 joins the body and 21 the right part, so all 12 rows
    // of both survive (the body may also hold red underpaint beneath its child).
    let column = |image: &Pixmap, x: u32| {
        (0..image.height())
            .filter(|&y| image.pixels()[(y * image.width() + x) as usize].alpha() > 0)
            .count()
    };
    assert_eq!(column(body, 20 - 4), 12);
    assert_eq!(column(right, 0), 12);
}

#[test]
fn parents_hold_underpaint_where_a_child_joins_or_covers_them() {
    // The arm is a child of the body; the body's outline covers the whole drawing, so the body continues beneath
    // the arm: turning the arm shows red body, not a hole.
    let at = |x: f32, y: f32| [x / 40.0, y / 20.0];
    let mut editor = Editor::new();
    editor
        .import_raster_parts(
            &body_and_arm(),
            "Doll",
            [0.0, 0.0],
            &[
                RasterRegion {
                    name: "Body".into(),
                    outline: vec![at(0.0, 0.0), at(40.0, 0.0), at(40.0, 20.0), at(0.0, 20.0)],
                    pivot: Some(at(20.0, 10.0)),
                    parent: None,
                },
                RasterRegion {
                    name: "Arm".into(),
                    outline: vec![at(23.0, 7.0), at(37.0, 7.0), at(37.0, 15.0), at(23.0, 15.0)],
                    pivot: Some(at(24.0, 11.0)),
                    parent: Some(0),
                },
            ],
        )
        .unwrap();
    let parts = parts_of(&editor);
    let (body, arm) = (&parts[0].1, &parts[1].1);
    assert_eq!((body.width(), body.height()), (32, 12));
    assert_eq!(opaque(body), 384, "the body is whole beneath the arm");
    let under = body.pixels()[(11 - 4) * 32 + (30 - 4)];
    assert_eq!(
        [under.red(), under.green(), under.blue(), under.alpha()],
        [255, 0, 0, 255],
        "filled with the body's red"
    );
    assert_eq!(opaque(arm), 72);
}

#[test]
fn fitted_import_resamples_to_at_most_2x_display_size_with_scale_one_and_one_undo() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let mut image = Pixmap::new(1000, 1000).unwrap();
    for (index, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (index % 1000, index / 1000);
        *pixel = match (x, y) {
            (100..450, 200..800) => [255, 40, 80, 255],
            (450..900, 350..650) => [40, 80, 255, 255],
            _ => [255, 255, 255, 255],
        };
    }
    let png = image.encode_png().unwrap();
    let mut editor = Editor::new();
    let before = editor.document().clone();
    let ToolResult::Json(report) = call_reference_tool(
        &mut editor,
        "import_reference_parts",
        &json!({
            "name": "Hero",
            "at": [10.0, 20.0],
            "fit": { "width": 200.0, "height": 200.0 },
            "regions": [
                {
                    "name": "Body",
                    "outline": [[0.08, 0.18], [0.46, 0.18], [0.46, 0.82], [0.08, 0.82]],
                    "pivot": [0.45, 0.5]
                },
                {
                    "name": "Arm",
                    "outline": [[0.44, 0.33], [0.92, 0.33], [0.92, 0.67], [0.44, 0.67]],
                    "pivot": [0.45, 0.5],
                    "parent": 0
                }
            ]
        }),
        &png,
    )
    .unwrap() else {
        panic!("expected json");
    };
    assert_eq!(report["width"], 200);
    assert_eq!(report["height"], 200);
    let root_id = report["id"].as_u64().unwrap() as u32;
    let objects = &editor.document().objects;
    let group = objects.iter().find(|o| o.id() == root_id).unwrap();
    assert_eq!(group.get(props::SCALE_X), None);
    assert_eq!(group.get(props::SCALE_Y), None);
    for image_obj in objects.iter().filter(|o| o.type_key == types::IMAGE) {
        let Some(vbie_format::Value::Id(asset_id)) = image_obj.get(props::ASSET_ID) else {
            panic!("missing asset id");
        };
        let asset = objects.iter().find(|o| o.id() == *asset_id).unwrap();
        let Some(vbie_format::Value::Bytes(bytes)) = asset.get(props::BYTES) else {
            panic!("missing asset bytes");
        };
        let decoded =
            vbie_raster::decode_image(vbie_draw::ImageMime::Png, bytes, 1024 * 1024).unwrap();
        let Some(vbie_format::Value::Float(display_w)) = image_obj.get(props::WIDTH) else {
            panic!("missing image width");
        };
        let Some(vbie_format::Value::Float(display_h)) = image_obj.get(props::HEIGHT) else {
            panic!("missing image height");
        };
        assert!(
            decoded.width() as f32 <= display_w * 2.0 + 1e-3
                && decoded.width() as f32 >= display_w * 1.9,
            "width ratio out of expected ~2x band: {} px / {} units",
            decoded.width(),
            display_w
        );
        assert!(
            decoded.height() as f32 <= display_h * 2.0 + 1e-3
                && decoded.height() as f32 >= display_h * 1.9,
            "height ratio out of expected ~2x band: {} px / {} units",
            decoded.height(),
            display_h
        );
    }
    assert!(editor.undo().unwrap());
    assert_eq!(editor.document(), &before);
}

#[test]
fn fitted_import_never_upscales_above_source_resolution() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let mut image = Pixmap::new(100, 100).unwrap();
    for (index, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (index % 100, index / 100);
        *pixel = if (20..80).contains(&x) && (20..80).contains(&y) {
            [255, 100, 50, 255]
        } else {
            [255, 255, 255, 255]
        };
    }
    let mut editor = Editor::new();
    let ToolResult::Json(report) = call_reference_tool(
        &mut editor,
        "import_reference_parts",
        &json!({ "name": "Small", "fit": { "width": 400.0, "height": 400.0 }, "regions": [] }),
        &image.encode_png().unwrap(),
    )
    .unwrap() else {
        panic!("expected json");
    };
    assert_eq!(
        (report["width"].as_u64(), report["height"].as_u64()),
        (Some(400), Some(400))
    );
    let part = first_part(&editor);
    assert_eq!((part.width(), part.height()), (60, 60));
    let image_obj = editor
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == types::IMAGE)
        .unwrap();
    assert_eq!(
        image_obj.get(props::WIDTH),
        Some(&vbie_format::Value::Float(240.0))
    );
    assert_eq!(
        image_obj.get(props::HEIGHT),
        Some(&vbie_format::Value::Float(240.0))
    );
}

#[test]
fn fitted_import_keeps_normalized_pivots_centers_and_supports_artboard_preset() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let mut image = Pixmap::new(1000, 500).unwrap();
    for (index, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (index % 1000, index / 1000);
        *pixel = match (x, y) {
            (100..500, 100..400) => [220, 40, 80, 255],
            (500..900, 150..350) => [40, 120, 240, 255],
            _ => [255, 255, 255, 255],
        };
    }
    let png = image.encode_png().unwrap();
    let regions = json!([
        {
            "name": "Body",
            "outline": [[0.08, 0.15], [0.52, 0.15], [0.52, 0.85], [0.08, 0.85]],
            "pivot": [0.3, 0.5]
        },
        {
            "name": "Tail",
            "outline": [[0.48, 0.25], [0.92, 0.25], [0.92, 0.75], [0.48, 0.75]],
            "pivot": [0.5, 0.5],
            "parent": 0
        }
    ]);
    let mut unfitted = Editor::new();
    let ToolResult::Json(unfit_report) = call_reference_tool(
        &mut unfitted,
        "import_reference_parts",
        &json!({ "name": "Fox", "regions": regions }),
        &png,
    )
    .unwrap() else {
        panic!("expected json");
    };
    let mut fitted = Editor::new();
    let ToolResult::Json(fit_report) = call_reference_tool(
        &mut fitted,
        "import_reference_parts",
        &json!({ "name": "Fox", "fit": "artboard", "regions": regions }),
        &png,
    )
    .unwrap() else {
        panic!("expected json");
    };
    // Default artboard is 400x400 -> 10% inset on each side = 320x320 -> 1000x500 fits into 320x160.
    assert_eq!(
        (
            unfit_report["width"].as_u64(),
            unfit_report["height"].as_u64()
        ),
        (Some(768), Some(384))
    );
    assert_eq!(
        (fit_report["width"].as_u64(), fit_report["height"].as_u64()),
        (Some(320), Some(160))
    );

    let norm_pivot = |ed: &Editor, bone_id: u32, w: f32, h: f32| {
        let b = ed
            .document()
            .objects
            .iter()
            .find(|o| o.id() == bone_id)
            .unwrap();
        let x = match b.get(props::X) {
            Some(vbie_format::Value::Float(v)) => *v,
            _ => 0.0,
        };
        let y = match b.get(props::Y) {
            Some(vbie_format::Value::Float(v)) => *v,
            _ => 0.0,
        };
        (x / w, y / h)
    };
    let u_body_bone = unfit_report["parts"][0]["boneId"].as_u64().unwrap() as u32;
    let f_body_bone = fit_report["parts"][0]["boneId"].as_u64().unwrap() as u32;
    let (ux, uy) = norm_pivot(&unfitted, u_body_bone, 768.0, 384.0);
    let (fx, fy) = norm_pivot(&fitted, f_body_bone, 320.0, 160.0);
    assert!(
        (ux - fx).abs() < 0.01 && (uy - fy).abs() < 0.01,
        "pivot mismatch: ({ux},{uy}) vs ({fx},{fy})"
    );

    let u_tail_bone = unfit_report["parts"][1]["boneId"].as_u64().unwrap() as u32;
    let f_tail_bone = fit_report["parts"][1]["boneId"].as_u64().unwrap() as u32;
    let (ux2, uy2) = norm_pivot(&unfitted, u_tail_bone, 768.0, 384.0);
    let (fx2, fy2) = norm_pivot(&fitted, f_tail_bone, 320.0, 160.0);
    assert!(
        (ux2 - fx2).abs() < 0.01 && (uy2 - fy2).abs() < 0.01,
        "child pivot mismatch: ({ux2},{uy2}) vs ({fx2},{fy2})"
    );

    let norm_img_pos = |ed: &Editor, img_id: u32, w: f32, h: f32| {
        let img = ed
            .document()
            .objects
            .iter()
            .find(|o| o.id() == img_id)
            .unwrap();
        let x = match img.get(props::X) {
            Some(vbie_format::Value::Float(v)) => *v,
            _ => 0.0,
        };
        let y = match img.get(props::Y) {
            Some(vbie_format::Value::Float(v)) => *v,
            _ => 0.0,
        };
        (x / w, y / h)
    };
    let (ucx, ucy) = norm_img_pos(
        &unfitted,
        unfit_report["parts"][0]["imageId"].as_u64().unwrap() as u32,
        768.0,
        384.0,
    );
    let (fcx, fcy) = norm_img_pos(
        &fitted,
        fit_report["parts"][0]["imageId"].as_u64().unwrap() as u32,
        320.0,
        160.0,
    );
    assert!(
        (ucx - fcx).abs() < 0.01 && (ucy - fcy).abs() < 0.01,
        "center offset mismatch: ({ucx},{ucy}) vs ({fcx},{fcy})"
    );
    let (ucx2, ucy2) = norm_img_pos(
        &unfitted,
        unfit_report["parts"][1]["imageId"].as_u64().unwrap() as u32,
        768.0,
        384.0,
    );
    let (fcx2, fcy2) = norm_img_pos(
        &fitted,
        fit_report["parts"][1]["imageId"].as_u64().unwrap() as u32,
        320.0,
        160.0,
    );
    assert!(
        (ucx2 - fcx2).abs() < 0.01 && (ucy2 - fcy2).abs() < 0.01,
        "child center offset mismatch: ({ucx2},{ucy2}) vs ({fcx2},{fcy2})"
    );
    let f_body_len = fitted
        .document()
        .objects
        .iter()
        .find(|o| o.id() == f_body_bone)
        .unwrap()
        .get(props::BONE_LENGTH);
    let u_body_len = unfitted
        .document()
        .objects
        .iter()
        .find(|o| o.id() == u_body_bone)
        .unwrap()
        .get(props::BONE_LENGTH);
    if let (Some(vbie_format::Value::Float(fl)), Some(vbie_format::Value::Float(ul))) =
        (f_body_len, u_body_len)
    {
        assert!(
            ((fl / 320.0) - (ul / 768.0)).abs() < 0.01,
            "boneLength mismatch: {fl} vs {ul}"
        );
    } else {
        panic!("missing boneLength");
    }
}

#[test]
fn fitted_import_rejects_invalid_fit_atomically() {
    use serde_json::json;
    use vbie_editor_core::tools::call_reference_tool;

    let mut editor = Editor::new();
    let before = editor.document().clone();
    let png = artwork();
    for bad_fit in [
        json!({ "width": 0.0, "height": 100.0 }),
        json!({ "width": 100.0, "height": 0.0 }),
        json!({ "width": -50.0, "height": 100.0 }),
        json!({ "width": 9000.0, "height": 100.0 }),
        json!({ "width": 100.0, "height": 100.0, "extra": true }),
        json!("invalid"),
    ] {
        assert!(
            call_reference_tool(
                &mut editor,
                "import_reference_parts",
                &json!({ "name": "Bad", "fit": bad_fit, "regions": [] }),
                &png,
            )
            .is_err(),
            "should reject fit {bad_fit}"
        );
    }
    assert_eq!(editor.document(), &before);
}

#[test]
fn fitted_import_bounds_artboard_preset_dimensions() {
    use serde_json::json;
    use vbie_editor_core::tools::call_reference_tool;

    let mut editor = Editor::new();
    let ab = editor.active_artboard().unwrap();
    editor
        .apply(
            &vbie_editor_core::parse_commands(&format!(
                r#"[{{"op":"set","id":{ab},"key":"width","value":0.5}}]"#
            ))
            .unwrap(),
        )
        .unwrap();
    let before = editor.document().clone();
    assert!(
        call_reference_tool(
            &mut editor,
            "import_reference_parts",
            &json!({ "name": "TinyBoard", "fit": "artboard", "regions": [] }),
            &artwork(),
        )
        .is_err()
    );
    assert_eq!(editor.document(), &before);
}

#[test]
fn reference_analysis_classifies_padlocks_as_flat_and_painted_art_as_not_flat() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let mut editor = Editor::new();
    for (name, bytes) in [
        (
            "lock-closed",
            include_bytes!("../../../../docs/agent-v3/lock-closed.png").as_slice(),
        ),
        (
            "lock-open",
            include_bytes!("../../../../docs/agent-v3/lock-open.png").as_slice(),
        ),
    ] {
        let ToolResult::Json(report) = call_reference_tool(
            &mut editor,
            "analyze_reference",
            &json!({ "colors": 8 }),
            bytes,
        )
        .unwrap() else {
            panic!("expected json");
        };
        assert_eq!(report["flatArt"], true, "{name} should be flat art");
    }

    // Radial-shaded sphere on white background.
    let mut sphere = Pixmap::new(256, 256).unwrap();
    for (idx, px) in sphere
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = ((idx % 256) as f32, (idx / 256) as f32);
        let (dx, dy) = (x - 128.0, y - 128.0);
        *px = if dx.hypot(dy) < 85.0 {
            let shade =
                (1.0 - ((dx + 30.0) / 85.0).hypot((dy + 35.0) / 85.0) * 0.65).clamp(0.25, 1.0);
            [
                (245.0 * shade) as u8,
                (135.0 * shade + 30.0 * (1.0 - shade)) as u8,
                (175.0 * shade + 40.0 * (1.0 - shade)) as u8,
                255,
            ]
        } else {
            [255, 255, 255, 255]
        };
    }
    let ToolResult::Json(sphere_report) = call_reference_tool(
        &mut editor,
        "analyze_reference",
        &json!({ "colors": 8 }),
        &sphere.encode_png().unwrap(),
    )
    .unwrap() else {
        panic!("expected json");
    };
    assert_eq!(
        sphere_report["flatArt"], false,
        "shaded sphere is not flat art"
    );

    // Multi-color painted character (body + ear + tail + smooth shading).
    let mut painted = Pixmap::new(256, 256).unwrap();
    for (idx, px) in painted
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = ((idx % 256) as f32, (idx / 256) as f32);
        let (dx, dy) = (x - 128.0, y - 140.0);
        let (ex, ey) = (x - 100.0, y - 70.0);
        let (tx, ty) = (x - 180.0, y - 160.0);
        *px = if dx.hypot(dy) < 70.0 {
            let sh = (1.0 - ((dx + 25.0) / 70.0).hypot((dy + 25.0) / 70.0) * 0.65).clamp(0.3, 1.0);
            [
                (245.0 * sh) as u8,
                (130.0 * sh + 20.0 * (1.0 - sh)) as u8,
                (170.0 * sh + 30.0 * (1.0 - sh)) as u8,
                255,
            ]
        } else if ex.hypot(ey) < 32.0 {
            let sh = (1.0 - ((ex + 10.0) / 32.0).hypot((ey + 10.0) / 32.0) * 0.6).clamp(0.3, 1.0);
            [
                (130.0 * sh + 20.0) as u8,
                (80.0 * sh + 10.0) as u8,
                (210.0 * sh + 20.0) as u8,
                255,
            ]
        } else if tx.hypot(ty) < 38.0 {
            let sh = (1.0 - ((tx - 10.0) / 38.0).hypot((ty + 10.0) / 38.0) * 0.65).clamp(0.3, 1.0);
            [
                (255.0 * sh) as u8,
                (205.0 * sh) as u8,
                (60.0 * sh + 30.0) as u8,
                255,
            ]
        } else {
            [255, 255, 255, 255]
        };
    }
    let ToolResult::Json(char_report) = call_reference_tool(
        &mut editor,
        "analyze_reference",
        &json!({ "colors": 8 }),
        &painted.encode_png().unwrap(),
    )
    .unwrap() else {
        panic!("expected json");
    };
    assert_eq!(
        char_report["flatArt"], false,
        "painted character is not flat art"
    );
}

#[test]
fn fitted_import_reports_upscale_ratio_and_warns_above_1_25x() {
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};

    let mut image = Pixmap::new(300, 300).unwrap();
    for (idx, px) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (idx % 300, idx / 300);
        *px = if (50..250).contains(&x) && (50..250).contains(&y) {
            [200, 60, 100, 255]
        } else {
            [255, 255, 255, 255]
        };
    }
    let png = image.encode_png().unwrap();
    let mut editor = Editor::new();

    let ToolResult::Json(warned) = call_reference_tool(
        &mut editor,
        "import_reference_parts",
        &json!({ "name": "Upscaled", "fit": { "width": 400.0, "height": 400.0 }, "regions": [] }),
        &png,
    )
    .unwrap() else {
        panic!("expected json");
    };
    let upscale = warned["upscale"].as_f64().unwrap();
    assert!((upscale - 400.0 / 300.0).abs() < 1e-4, "upscale={upscale}");
    assert_eq!(
        warned["warning"],
        "reference is smaller than its display size; expect blur"
    );

    let ToolResult::Json(ok) = call_reference_tool(
        &mut editor,
        "import_reference_parts",
        &json!({ "name": "Safe", "fit": { "width": 360.0, "height": 360.0 }, "regions": [] }),
        &png,
    )
    .unwrap() else {
        panic!("expected json");
    };
    assert!((ok["upscale"].as_f64().unwrap() - 1.2).abs() < 1e-4);
    assert!(ok.get("warning").is_none());

    let ToolResult::Json(downscaled) = call_reference_tool(
        &mut editor,
        "import_reference_parts",
        &json!({ "name": "Down", "fit": { "width": 200.0, "height": 200.0 }, "regions": [] }),
        &png,
    )
    .unwrap() else {
        panic!("expected json");
    };
    assert!((downscaled["upscale"].as_f64().unwrap() - 200.0 / 300.0).abs() < 1e-4);
    assert!(downscaled.get("warning").is_none());

    let ToolResult::Json(unfitted) = call_reference_tool(
        &mut editor,
        "import_reference_parts",
        &json!({ "name": "Raw", "regions": [] }),
        &png,
    )
    .unwrap() else {
        panic!("expected json");
    };
    assert!(unfitted.get("upscale").is_none());
    assert!(unfitted.get("warning").is_none());
}

fn shoulder_and_arm_scaled(scale: u32) -> Vec<u8> {
    let (w, h) = (40 * scale, 20 * scale);
    let mut image = Pixmap::new(w, h).unwrap();
    for (index, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = ((index as u32 % w) / scale, (index as u32 / w) / scale);
        *pixel = match (x, y) {
            (24..36, 8..14) => [0, 0, 255, 255],
            (4..24, 4..16) => [255, 0, 0, 255],
            _ => [255, 255, 255, 255],
        };
    }
    image.encode_png().unwrap()
}

#[test]
fn child_pivot_snaps_to_joint_contact_within_threshold_and_keeps_far_pivot() {
    use vbie_editor_core::RasterImport;
    // 10x scaled shoulder+arm: 400x200, body x 40..240, arm x 240..360 (w=120), y 80..140 (h=60).
    // 12% of child size (120) = 14.4 px. Contact centroid is exact shoulder line x=240.5, y=110.0.
    let at = |x: f32, y: f32| [x / 400.0, y / 200.0];
    let mut editor = Editor::new();
    let snapped: RasterImport = editor
        .import_raster_parts(
            &shoulder_and_arm_scaled(10),
            "Doll",
            [0.0, 0.0],
            &[
                RasterRegion {
                    name: "Body".into(),
                    outline: vec![
                        at(0.0, 0.0),
                        at(240.0, 0.0),
                        at(240.0, 200.0),
                        at(0.0, 200.0),
                    ],
                    pivot: Some(at(120.0, 100.0)),
                    parent: None,
                },
                RasterRegion {
                    name: "Arm".into(),
                    outline: vec![
                        at(240.0, 80.0),
                        at(360.0, 80.0),
                        at(360.0, 140.0),
                        at(240.0, 140.0),
                    ],
                    // 8 px off the true shoulder contact (240.5, 110.0)
                    pivot: Some(at(248.5, 110.0)),
                    parent: Some(0),
                },
            ],
        )
        .unwrap();
    assert_eq!(snapped.parts[0].pivot_source, "model");
    assert_eq!(snapped.parts[1].pivot_source, "joint");
    assert_eq!(snapped.parts[1].pivot_distance, None);
    let body_bone = editor
        .document()
        .objects
        .iter()
        .find(|o| o.id() == snapped.parts[0].bone_id)
        .unwrap();
    let arm_bone = editor
        .document()
        .objects
        .iter()
        .find(|o| o.id() == snapped.parts[1].bone_id)
        .unwrap();
    let f = |o: &vbie_format::Object, k: u16| match o.get(k) {
        Some(vbie_format::Value::Float(v)) => *v,
        _ => 0.0,
    };
    let arm_world = [
        f(body_bone, props::X) + f(arm_bone, props::X),
        f(body_bone, props::Y) + f(arm_bone, props::Y),
    ];
    assert!(
        (arm_world[0] - 240.5).abs() <= 1.0 && (arm_world[1] - 110.0).abs() <= 1.0,
        "expected pivot within 1 px of (240.5, 110.0), got {arm_world:?}"
    );

    // Far pivot (40 px off > 14.4 px threshold): kept at model pivot and distance reported.
    let mut editor_far = Editor::new();
    let kept: RasterImport = editor_far
        .import_raster_parts(
            &shoulder_and_arm_scaled(10),
            "Doll",
            [0.0, 0.0],
            &[
                RasterRegion {
                    name: "Body".into(),
                    outline: vec![
                        at(0.0, 0.0),
                        at(240.0, 0.0),
                        at(240.0, 200.0),
                        at(0.0, 200.0),
                    ],
                    pivot: Some(at(120.0, 100.0)),
                    parent: None,
                },
                RasterRegion {
                    name: "Arm".into(),
                    outline: vec![
                        at(240.0, 80.0),
                        at(360.0, 80.0),
                        at(360.0, 140.0),
                        at(240.0, 140.0),
                    ],
                    pivot: Some(at(280.5, 110.0)),
                    parent: Some(0),
                },
            ],
        )
        .unwrap();
    assert_eq!(kept.parts[1].pivot_source, "model");
    let dist = kept.parts[1]
        .pivot_distance
        .expect("far pivot reports distance");
    assert!((dist - 40.0).abs() <= 1.5, "distance={dist}");
    let body_bone = editor_far
        .document()
        .objects
        .iter()
        .find(|o| o.id() == kept.parts[0].bone_id)
        .unwrap();
    let arm_bone = editor_far
        .document()
        .objects
        .iter()
        .find(|o| o.id() == kept.parts[1].bone_id)
        .unwrap();
    let arm_world = [
        f(body_bone, props::X) + f(arm_bone, props::X),
        f(body_bone, props::Y) + f(arm_bone, props::Y),
    ];
    assert!(
        (arm_world[0] - 280.5).abs() <= 0.5 && (arm_world[1] - 110.0).abs() <= 0.5,
        "expected model pivot kept at (280.5, 110.0), got {arm_world:?}"
    );

    // Also cover `body_and_arm()` with `pivot: None` (auto-joint) and fitted JSON output.
    use serde_json::json;
    use vbie_editor_core::tools::{ToolResult, call_reference_tool};
    let mut editor_auto = Editor::new();
    let ToolResult::Json(auto_report) = call_reference_tool(
        &mut editor_auto,
        "import_reference_parts",
        &json!({
            "name": "DollAuto",
            "fit": { "width": 200.0, "height": 100.0 },
            "regions": [
                { "name": "Body", "outline": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] },
                { "name": "Arm", "outline": [[0.6, 0.4], [0.9, 0.4], [0.9, 0.7], [0.6, 0.7]], "parent": 0 }
            ]
        }),
        &body_and_arm(),
    )
    .unwrap() else {
        panic!("expected json");
    };
    assert_eq!(auto_report["parts"][0]["pivotSource"], "model");
    assert_eq!(auto_report["parts"][1]["pivotSource"], "joint");
    assert!(auto_report["parts"][1].get("pivotDistance").is_none());
}

#[test]
fn child_seam_bordering_parent_is_feathered_while_silhouette_is_unchanged() {
    let at = |x: f32, y: f32| [x / 40.0, y / 20.0];
    let mut editor = Editor::new();
    editor
        .import_raster_parts(
            &body_and_arm(),
            "Doll",
            [0.0, 0.0],
            &[
                RasterRegion {
                    name: "Body".into(),
                    outline: vec![at(0.0, 0.0), at(40.0, 0.0), at(40.0, 20.0), at(0.0, 20.0)],
                    pivot: Some(at(20.0, 10.0)),
                    parent: None,
                },
                RasterRegion {
                    name: "Arm".into(),
                    outline: vec![at(24.0, 8.0), at(36.0, 8.0), at(36.0, 14.0), at(24.0, 14.0)],
                    pivot: Some(at(24.5, 11.0)),
                    parent: Some(0),
                },
            ],
        )
        .unwrap();
    let parts = parts_of(&editor);
    let arm = &parts[1].1;
    // Arm is x=24..36 (width 12), y=8..14 (height 6).
    assert_eq!((arm.width(), arm.height()), (12, 6));
    let px = |x: u32, y: u32| arm.pixels()[(y * arm.width() + x) as usize];
    // Left column (x=0) borders parent body: feathered into (0, 255) and stays premultiplied.
    let seam = px(0, 3);
    assert!(
        (1..255).contains(&seam.alpha()),
        "seam alpha should be in (0, 255), got {}",
        seam.alpha()
    );
    assert!(
        seam.red() <= seam.alpha() && seam.green() <= seam.alpha() && seam.blue() <= seam.alpha()
    );
    // Soft ramp pixel one column in (x=1, y=3) also softens slightly, while deeper interior stays solid.
    let ramp = px(1, 3);
    assert!(
        ramp.alpha() > seam.alpha() && ramp.alpha() < 255,
        "ramp alpha {} should lie between seam {} and 255",
        ramp.alpha(),
        seam.alpha()
    );
    let interior = px(4, 3);
    assert_eq!(interior.alpha(), 255, "interior pixel stays opaque");
    // Right edge (x=11, y=3) borders only background (NONE): untouched opaque blue (not feathered by seam).
    let silhouette = px(11, 3);
    assert_eq!(
        [
            silhouette.red(),
            silhouette.green(),
            silhouette.blue(),
            silhouette.alpha()
        ],
        [0, 0, 255, 255],
        "silhouette pixel next to background must stay unchanged"
    );
}
