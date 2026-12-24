//! `draw_pixels` and `brush_stroke`: art-style tools that bake to plain vector shapes in one undo step.
#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vbie_editor_core::Editor;
use vbie_editor_core::tools::{ToolResult, call_tool};

fn call(editor: &mut Editor, name: &str, args: &Value) -> Result<Value, String> {
    match call_tool(editor, name, args, &[]) {
        Ok(ToolResult::Json(value)) => Ok(value),
        Ok(ToolResult::Png(_)) => Err("png".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// The RGBA of `(x, y)` in a 400 x 400 render of the default 400 x 400 artboard.
fn pixels(
    editor: &mut Editor,
    animation: Option<u64>,
    time: f32,
) -> impl Fn(u32, u32) -> [u8; 4] + use<> {
    let args = match animation {
        Some(id) => json!({"animation": id, "time": time, "width": 400, "height": 400}),
        None => json!({"width": 400, "height": 400}),
    };
    let Ok(ToolResult::Png(png)) = call_tool(editor, "render_frame", &args, &[]) else {
        panic!("no render")
    };
    let map = vbie_raster::Pixmap::decode_png(&png).unwrap();
    move |x, y| {
        let c = map.pixel(x, y).unwrap().demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

#[test]
fn a_sprite_fills_exactly_its_cells_centered_at_the_point() {
    let mut editor = Editor::new();
    let before = editor.save_json();
    let out = call(
        &mut editor,
        "draw_pixels",
        &json!({"name": "gem", "at": [200, 200], "pixelSize": 10,
        "palette": {"r": "#FF0000", "b": "#0000FF"}, "rows": ["rrr.", "rbr.", "rrrb"]}),
    )
    .unwrap();
    assert_eq!(out["size"], json!([40.0, 30.0]));
    let at = pixels(&mut editor, None, 0.0);
    // The 4 x 3 grid starts at (180, 185).
    let cell = |col: u32, row: u32| at(180 + col * 10 + 5, 185 + row * 10 + 5);
    assert_eq!((cell(0, 0), cell(2, 2)), (RED, RED));
    assert_eq!(
        (cell(1, 1), cell(3, 2)),
        (BLUE, BLUE),
        "the hole and the corner are blue"
    );
    assert_eq!(cell(3, 0)[3], 0, "a dot is transparent");
    assert_eq!((at(180, 185), at(179, 185)[3]), (RED, 0), "edges are sharp");
    editor.undo().unwrap();
    assert_eq!(editor.save_json(), before, "one undo step");
}

#[test]
fn colors_leave_no_seam_when_the_grid_misses_the_pixels() {
    let mut editor = Editor::new();
    call(&mut editor, "draw_pixels", &json!({"name": "s", "at": [200, 200], "pixelSize": 7.3,
        "palette": {"r": "#FF0000", "b": "#0000FF", "g": "#00FF00"}, "rows": ["rbg", "bgr", "grb"]})).unwrap();
    let at = pixels(&mut editor, None, 0.0);
    for y in 191..209 {
        for x in 191..209 {
            assert_eq!(at(x, y)[3], 255, "background shows through at {x},{y}");
        }
    }
}

#[test]
fn mirror_draws_the_right_half() {
    let mut editor = Editor::new();
    let out = call(
        &mut editor,
        "draw_pixels",
        &json!({"name": "m", "at": [200, 200], "pixelSize": 10,
        "palette": {"r": "#FF0000", "b": "#0000FF"}, "rows": ["br"], "mirror": true}),
    )
    .unwrap();
    assert_eq!(out["size"], json!([40.0, 10.0]));
    let at = pixels(&mut editor, None, 0.0);
    assert_eq!(
        [185, 195, 205, 215].map(|x| at(x, 200)),
        [BLUE, RED, RED, BLUE]
    );
}

#[test]
fn frames_flip_one_at_a_time_in_a_new_loop_or_an_existing_animation() {
    let sprite = |extra: Value| {
        let mut args = json!({"name": "blink", "at": [200, 200], "pixelSize": 20, "fps": 4,
            "palette": {"r": "#FF0000", "b": "#0000FF"}, "frames": [["r"], ["b"]]});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        args
    };
    let mut editor = Editor::new();
    let out = call(&mut editor, "draw_pixels", &sprite(json!({}))).unwrap();
    let id = out["animationId"].as_u64().unwrap();
    let animation = call(&mut editor, "get_animation", &json!({"id": id})).unwrap();
    assert_eq!(
        (&animation["duration"], &animation["loop"]),
        (&json!(0.5), &json!("loop"))
    );
    assert_eq!(out["frameIds"].as_array().unwrap().len(), 2);
    assert_eq!(
        pixels(&mut editor, None, 0.0)(200, 200),
        RED,
        "at rest only the first frame shows"
    );
    assert_eq!(pixels(&mut editor, Some(id), 0.1)(200, 200), RED);
    assert_eq!(pixels(&mut editor, Some(id), 0.3)(200, 200), BLUE);

    let mut editor = Editor::new();
    let made = call(
        &mut editor,
        "apply_commands",
        &json!({"commands": [{"op": "addAnimation", "ref": "$a", "name": "walk", "duration": 2}]}),
    )
    .unwrap();
    let id = made["refs"]["$a"].as_u64().unwrap();
    call(
        &mut editor,
        "draw_pixels",
        &sprite(json!({"animationId": id})),
    )
    .unwrap();
    assert_eq!(pixels(&mut editor, Some(id), 1.6)(200, 200), RED);
    assert_eq!(
        pixels(&mut editor, Some(id), 1.9)(200, 200),
        BLUE,
        "the cycle repeats to the end"
    );
}

#[test]
fn bad_sprites_are_refused_with_the_row_and_leave_the_document_alone() {
    let mut editor = Editor::new();
    let before = editor.save_json();
    let base = json!({"name": "x", "at": [0, 0], "pixelSize": 4, "palette": {"r": "#FF0000"}});
    for (extra, expect) in [
        (json!({"rows": ["rr", "r"]}), "row 2 has 1"),
        (json!({"rows": ["rz"]}), "'z'"),
        (json!({"rows": ["r".repeat(65)]}), "64"),
        (json!({"rows": ["."]}), "empty"),
        (json!({}), "rows or frames"),
        (json!({"frames": [["r"], ["rr"]]}), "frame 2"),
        (json!({"frames": [["r"], ["r"]], "animationId": 999}), "999"),
        (json!({"rows": ["r"], "pixelSize": 0}), "pixelSize"),
        (
            json!({"rows": ["r"], "palette": {"r": "#80FF0000"}}),
            "#RRGGBB",
        ),
        (
            json!({"rows": ["r"], "palette": {"rr": "#FF0000"}}),
            "one character",
        ),
    ] {
        let mut args = base.clone();
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let error = call(&mut editor, "draw_pixels", &args).unwrap_err();
        assert!(error.contains(expect), "{expect}: {error}");
        assert_eq!(editor.save_json(), before);
    }
}

fn line(extra: Value) -> Value {
    let mut args = json!({"name": "line", "seed": 7, "strokes": [
        {"points": [[100, 200], [300, 200]], "width": 20, "color": "#FF0000"}]});
    args.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    args
}

/// Painted pixels in the column at `x`.
fn thickness(at: &impl Fn(u32, u32) -> [u8; 4], x: u32) -> usize {
    (150..250).filter(|&y| at(x, y)[3] > 127).count()
}

#[test]
fn ink_swells_in_the_middle_and_marker_keeps_its_width() {
    let mut editor = Editor::new();
    let before = editor.save_json();
    call(
        &mut editor,
        "brush_stroke",
        &line(json!({"brush": "ink", "wobble": 0})),
    )
    .unwrap();
    let at = pixels(&mut editor, None, 0.0);
    let [start, middle, end] = [106, 200, 294].map(|x| thickness(&at, x));
    assert!((18..=21).contains(&middle), "{middle}");
    assert!(
        start < middle * 2 / 3 && end < middle * 2 / 3,
        "{start} {middle} {end}"
    );
    editor.undo().unwrap();
    assert_eq!(editor.save_json(), before, "one undo step");

    call(
        &mut editor,
        "brush_stroke",
        &line(json!({"brush": "marker", "wobble": 0})),
    )
    .unwrap();
    let at = pixels(&mut editor, None, 0.0);
    for x in [110, 200, 290] {
        assert!(
            (18..=21).contains(&thickness(&at, x)),
            "{x}: {}",
            thickness(&at, x)
        );
    }
}

#[test]
fn pressure_sets_the_width_and_a_dry_brush_leaves_gaps() {
    let mut editor = Editor::new();
    let mut args = line(json!({"brush": "marker", "wobble": 0}));
    args["strokes"][0]["points"] = json!([[100, 200, 1], [300, 200, 0.25]]);
    call(&mut editor, "brush_stroke", &args).unwrap();
    let at = pixels(&mut editor, None, 0.0);
    assert!(
        thickness(&at, 120) > 2 * thickness(&at, 280),
        "{} {}",
        thickness(&at, 120),
        thickness(&at, 280)
    );

    let mut editor = Editor::new();
    call(&mut editor, "brush_stroke", &line(json!({"brush": "dry"}))).unwrap();
    let dry = pixels(&mut editor, None, 0.0);
    let painted = (100..300).map(|x| thickness(&dry, x)).collect::<Vec<_>>();
    assert!(painted.iter().sum::<usize>() > 200 * 8);
    assert!(
        painted[2] < painted[100],
        "bristles start at different places"
    );
    let gap = (110..290).any(|x| {
        (150..250)
            .skip_while(|&y| dry(x, y)[3] < 128)
            .skip_while(|&y| dry(x, y)[3] > 64)
            .any(|y| dry(x, y)[3] > 127)
    });
    assert!(gap, "paper shows between bristles");
}

#[test]
fn a_closed_stroke_joins_and_its_fill_covers_the_inside() {
    let mut editor = Editor::new();
    call(
        &mut editor,
        "brush_stroke",
        &json!({"name": "blob", "wobble": 0.3, "strokes": [{
        "name": "body", "points": [[120, 200], [200, 120], [280, 200], [200, 280]], "closed": true,
        "width": 8, "color": "#0000FF", "fill": "#FF0000"}]}),
    )
    .unwrap();
    let at = pixels(&mut editor, None, 0.0);
    assert_eq!(at(200, 200), RED);
    let blue = |x: u32, y: u32| {
        let c = at(x, y);
        c[2] > 200 && c[0] < 60
    };
    for (xs, ys) in [
        ((112..128), (200..201)),
        ((272..288), (200..201)),
        ((200..201), (112..128)),
        ((200..201), (272..288)),
    ] {
        assert!(
            xs.clone().any(|x| ys.clone().any(|y| blue(x, y))),
            "outline missing at {xs:?} {ys:?}"
        );
    }
    let nodes = call(&mut editor, "query_nodes", &json!({"nameContains": "body"})).unwrap();
    assert!(nodes.to_string().contains("body"), "{nodes}");
}

#[test]
fn the_same_seed_repeats_and_boiling_redraws_the_line() {
    let draw = |seed: u64| {
        let mut editor = Editor::new();
        call(&mut editor, "brush_stroke", &line(json!({"seed": seed}))).unwrap();
        editor.save_json()
    };
    assert_eq!(draw(1), draw(1));
    assert_ne!(draw(1), draw(2));

    let mut editor = Editor::new();
    let out = call(
        &mut editor,
        "brush_stroke",
        &line(json!({"wobble": 1, "boil": {"frames": 3, "fps": 10}})),
    )
    .unwrap();
    assert_eq!(out["frameIds"].as_array().unwrap().len(), 3);
    let id = out["animationId"].as_u64().unwrap();
    let shot = |editor: &mut Editor, t: f32| {
        let at = pixels(editor, Some(id), t);
        (150..250)
            .flat_map(|y| (90..310).map(move |x| (x, y)))
            .map(|(x, y)| at(x, y)[3])
            .collect::<Vec<_>>()
    };
    let (a, b) = (shot(&mut editor, 0.05), shot(&mut editor, 0.15));
    assert_ne!(a, b, "each drawing differs");
    assert_eq!(a, shot(&mut editor, 0.02), "and holds for its frame");
}

#[test]
fn bad_strokes_are_refused_and_leave_the_document_alone() {
    let mut editor = Editor::new();
    let before = editor.save_json();
    for (key, value, expect) in [
        ("points", json!([[0, 0]]), "points"),
        ("points", json!([[5, 5], [5, 5]]), "length"),
        ("points", json!([[0, 0, 2], [5, 5]]), "pressure"),
        ("points", json!([[0, 0], [1e30, 5]]), "coordinates"),
        ("width", json!(0), "width"),
        ("color", json!("red"), "#RRGGBB"),
        ("fill", json!("#FF0000"), "closed"),
    ] {
        let mut args = line(json!({}));
        args["strokes"][0][key] = value;
        let error = call(&mut editor, "brush_stroke", &args).unwrap_err();
        assert!(error.contains(expect), "{expect}: {error}");
        assert_eq!(editor.save_json(), before);
    }
}

#[test]
fn the_largest_accepted_art_stays_small_and_fast() {
    let start = std::time::Instant::now();
    let checker = |odd: usize| {
        (0..64)
            .map(|y| {
                (0..64)
                    .map(|x| if (x + y) % 2 == odd { 'r' } else { '.' })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
    };
    let mut editor = Editor::new();
    let frames: Vec<_> = (0..16).map(|i| checker(i % 2)).collect();
    let error = call(&mut editor, "draw_pixels", &json!({"name": "c", "at": [0, 0], "pixelSize": 1, "palette": {"r": "#FF0000"}, "frames": frames})).unwrap_err();
    assert!(error.contains("detailed"), "{error}");
    let points: Vec<_> = (0..64)
        .map(|i| json!([if i % 2 == 0 { -10_000 } else { 10_000 }, i * 100]))
        .collect();
    let stroke = json!({"points": points, "width": 0.5, "color": "#000000"});
    let _ = call(
        &mut editor,
        "brush_stroke",
        &json!({"name": "z", "brush": "dry", "strokes": vec![stroke; 64], "boil": {"frames": 4}}),
    );
    assert!(editor.save_json().len() < 8 * 1024 * 1024);
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

#[test]
fn a_refused_flipbook_leaves_nothing_in_the_callers_transaction() {
    let mut editor = Editor::new();
    let made = call(
        &mut editor,
        "apply_commands",
        &json!({"commands": [{"op": "addAnimation", "ref": "$a", "name": "long", "duration": 600, "loop": "loop"}]}),
    )
    .unwrap();
    editor.begin().unwrap();
    let before = editor.save_json();
    // An unknown animation, an object that is not one, and one too long to flip through.
    for id in [json!(999), json!(1), made["refs"]["$a"].clone()] {
        let sprite = json!({"name": "s", "at": [200, 200], "pixelSize": 10, "palette": {"r": "#FF0000"},
            "frames": [["r."], [".r"]], "fps": 10, "animationId": id});
        let line = json!({"name": "l", "strokes": [{"points": [[50, 50], [200, 90]], "width": 8, "color": "#000000"}],
            "boil": {"frames": 2, "fps": 10, "animationId": id}});
        assert!(call(&mut editor, "draw_pixels", &sprite).is_err(), "{id}");
        assert!(call(&mut editor, "brush_stroke", &line).is_err(), "{id}");
        assert_eq!(editor.save_json(), before, "{id}");
    }
}
