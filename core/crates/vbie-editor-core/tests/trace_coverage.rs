//! A curved trace covers everything the pixel-exact trace covers: no transparent pinholes or seams inside artwork.
#![allow(clippy::unwrap_used)]

use serde_json::json;
use vbie_editor_core::Editor;
use vbie_editor_core::tools::call_reference_tool;

const SIZE: u32 = 400;

fn alpha(editor: &mut Editor) -> Vec<u8> {
    editor.draw(None, 0.0).unwrap();
    let image = vbie_raster::render(editor.draw_list(), SIZE, SIZE).unwrap();
    image
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[3])
        .collect()
}

/// Pixels whose whole 5x5 neighborhood is opaque in `exact` but that are mostly transparent in `curved`.
fn interior_holes(exact: &[u8], curved: &[u8]) -> usize {
    let n = SIZE as usize;
    let solid = |x: usize, y: usize| {
        (y - 2..=y + 2).all(|yy| (x - 2..=x + 2).all(|xx| exact[yy * n + xx] == 255))
    };
    (2..n - 2)
        .flat_map(|y| (2..n - 2).map(move |x| (x, y)))
        .filter(|&(x, y)| solid(x, y) && curved[y * n + x] < 128)
        .count()
}

#[test]
fn curved_padlock_traces_leave_no_interior_holes() {
    for (name, bytes) in [
        (
            "closed",
            include_bytes!("../../../../docs/agent-v3/lock-closed.png").as_slice(),
        ),
        (
            "open",
            include_bytes!("../../../../docs/agent-v3/lock-open.png").as_slice(),
        ),
    ] {
        for colors in [8u8, 16] {
            let mut exact = Editor::new();
            exact
                .trace_raster(bytes, "Lock", [0.0, 0.0], colors)
                .unwrap();
            let mut curved = Editor::new();
            call_reference_tool(
                &mut curved,
                "trace_reference",
                &json!({"name": "Lock", "colors": colors}),
                bytes,
            )
            .unwrap();
            let holes = interior_holes(&alpha(&mut exact), &alpha(&mut curved));
            assert_eq!(holes, 0, "{name} with {colors} colors");
        }
    }
}

#[test]
fn single_pixel_specks_do_not_punch_holes() {
    let mut image = vbie_raster::Pixmap::new(32, 32).unwrap();
    for (i, px) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (i % 32, i / 32);
        *px = if (x, y) == (16, 16) || (y == 8 && (x == 8 || x == 9)) {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        };
    }
    let bytes = image.encode_png().unwrap();
    let mut exact = Editor::new();
    exact.trace_raster(&bytes, "Speck", [0.0, 0.0], 2).unwrap();
    let mut curved = Editor::new();
    call_reference_tool(
        &mut curved,
        "trace_reference",
        &json!({"name": "Speck", "colors": 2}),
        &bytes,
    )
    .unwrap();
    assert_eq!(interior_holes(&alpha(&mut exact), &alpha(&mut curved)), 0);
}
