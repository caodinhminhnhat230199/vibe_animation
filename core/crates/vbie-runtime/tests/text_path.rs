//! Format 1.11: text that follows the path of a shape (`Text.textPathId`, `textPathOffset`).

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use std::sync::Arc;

use serde_json::{Value, json};
use vbie_draw::{Command, Encoder, Path, decode};
use vbie_runtime::{File, Fit, Instance, Viewport};

const RING: f32 = 100.0;

/// A 200-wide artboard with a horizontal 100-long guide (or a ring of radius 100) and one text.
fn doc(text: &str, edit: impl Fn(&mut Value)) -> Value {
    let font: Value =
        serde_json::from_slice(include_bytes!("../../../../fixtures/text.vbie.json")).unwrap();
    let font = font["objects"][1]["bytes"].clone();
    let mut d = json!({"format": "vbie", "version": {"major": 1, "minor": 11}, "objects": [
        {"type": "Artboard", "id": 1, "width": 200, "height": 200},
        {"type": "FontAsset", "id": 2, "bytes": font},
        {"type": "Shape", "id": 3, "parentId": 1, "x": 50, "y": 100},
        {"type": "PointsPath", "id": 4, "parentId": 3, "closed": false},
        {"type": "Vertex", "id": 5, "parentId": 4, "x": 0, "y": 0},
        {"type": "Vertex", "id": 6, "parentId": 4, "x": 100, "y": 0},
        {"type": "Text", "id": 7, "parentId": 1, "x": 20, "y": 30, "width": 0, "height": 0, "textPathId": 3},
        {"type": "TextRun", "id": 8, "parentId": 7, "name": "run", "text": text, "fontId": 2,
         "fontSize": 20, "color": "#FF000000"},
    ]});
    edit(&mut d);
    d
}

fn ring(d: &mut Value) {
    let objects = d["objects"].as_array_mut().unwrap();
    objects.retain(|o| ![5, 6].contains(&o["id"].as_u64().unwrap()));
    objects[3] = json!({"type": "Ellipse", "id": 4, "parentId": 3, "width": 2.0 * RING, "height": 2.0 * RING});
}

fn open(d: &Value) -> Instance {
    let (doc, _) = vbie_format::read_json(d.to_string().as_bytes()).unwrap();
    Instance::new(Arc::new(File::from_document(&doc)), None, None).unwrap()
}

/// The bounds `[x0, y0, x1, y1]` of the text's glyphs in artboard units, `None` without glyphs.
fn glyphs(inst: &Instance) -> Option<[f32; 4]> {
    let node = inst.nodes().into_iter().find(|n| n.id == 7).unwrap();
    let area: &Path = node.geometry.as_deref()?;
    let m = node.world.0;
    let points =
        (area.points.iter()).map(|p| [0, 1].map(|i| m[i] * p[0] + m[i + 2] * p[1] + m[i + 4]));
    Some(
        points.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        }),
    )
}

fn commands(inst: &mut Instance) -> Vec<Command> {
    let mut out = Encoder::new();
    let view = Viewport {
        width: 200.0,
        height: 200.0,
        fit: Fit::Contain,
    };
    inst.draw(view, &mut out);
    decode(out.as_bytes()).unwrap()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 2.5
}

#[test]
fn text_stands_on_the_guide_wherever_the_text_itself_is() {
    let [x0, _, _, y1] = glyphs(&open(&doc("HHH", |_| ()))).unwrap();
    assert!(close(x0, 50.0) && close(y1, 100.0), "{x0} {y1}");
    // Moving the text changes nothing: its letters still start on the guide.
    let moved = glyphs(&open(&doc("HHH", |d| d["objects"][6]["x"] = json!(150)))).unwrap();
    assert!(close(moved[0], x0) && close(moved[3], y1), "{moved:?}");
    // Turning it neither, seen as the box of a box turned by 0.7: the start stays near the guide.
    let turned = glyphs(&open(&doc("HHH", |d| {
        d["objects"][6]["rotation"] = json!(0.7);
    })))
    .unwrap();
    assert!(
        (turned[0] - x0).abs() < 25.0 && (turned[3] - y1).abs() < 25.0,
        "{turned:?}"
    );
    // Moving the guide moves the text.
    let guide = doc("HHH", |d| d["objects"][2]["y"] = json!(150));
    assert!(close(glyphs(&open(&guide)).unwrap()[3], 150.0));
}

#[test]
fn alignment_offset_and_lines_follow_the_guide() {
    let at = |align: &str, offset: f32| {
        let d = doc("HHH", |d| {
            d["objects"][6]["align"] = json!(align);
            d["objects"][6]["textPathOffset"] = json!(offset);
        });
        glyphs(&open(&d))
    };
    let [x0, _, x1, _] = at("right", 0.0).unwrap();
    assert!(close(x1, 150.0), "{x1}");
    let [c0, _, c1, _] = at("center", 0.0).unwrap();
    assert!(close((c0 + c1) / 2.0, 100.0) && c0 < x0);
    assert!(close(at("left", 0.25).unwrap()[0], 75.0));
    // Past the end of an open guide nothing shows.
    assert!(at("left", 1.5).is_none());
    // A second line stands under the first; wrapping is off.
    let lines = doc("HHH\nHHH", |d| {
        d["objects"][6]["wrap"] = json!("wrap");
        d["objects"][6]["width"] = json!(10);
    });
    let [_, _, _, y1] = glyphs(&open(&lines)).unwrap();
    assert!(close(y1, 124.0), "{y1}");
}

#[test]
fn text_goes_around_a_closed_guide_once() {
    let long = doc(&"H".repeat(200), ring);
    let short = doc(&"H".repeat(60), ring);
    let verbs = |d: &Value| -> usize {
        (commands(&mut open(d)).iter())
            .map(|c| match c {
                Command::DefinePath { id, path } if *id > 1 => path.verbs.len(),
                _ => 0,
            })
            .sum()
    };
    let one = verbs(&doc("H", ring));
    // 60 letters of about 14.3 units need 856 of the 628 units there are.
    assert_eq!(verbs(&long), verbs(&short));
    assert!(
        (40..46).contains(&(verbs(&long) / one)),
        "{}",
        verbs(&long) / one
    );
    let [x0, y0, x1, y1] = glyphs(&open(&long)).unwrap();
    assert!(x0 < -60.0 && y0 < -10.0 && x1 > 160.0 && y1 > 210.0);
}

#[test]
fn a_missing_or_empty_guide_leaves_the_text_straight() {
    let straight = |edit: fn(&mut Value)| {
        let [x0, y0, x1, y1] = glyphs(&open(&doc("HHH", edit))).unwrap();
        close((x0 + x1) / 2.0, 20.0) && close((y0 + y1) / 2.0, 30.0)
    };
    assert!(straight(|d| {
        d["objects"][6]
            .as_object_mut()
            .unwrap()
            .remove("textPathId");
    }));
    let collapsed = doc("HHH", |d| d["objects"][5]["x"] = json!(0));
    assert!(commands(&mut open(&collapsed)).len() > 2);
    for bad in [f32::MAX, -f32::MAX] {
        let d = doc("HHH", |d| d["objects"][6]["textPathOffset"] = json!(bad));
        commands(&mut open(&d));
        let d = doc("HHH", |d| d["objects"][5]["x"] = json!(bad));
        commands(&mut open(&d));
    }
    // A text squashed flat has no space to follow the guide in.
    commands(&mut open(&doc("HHH", |d| {
        d["objects"][6]["scaleX"] = json!(0)
    })));
}

#[test]
fn new_text_and_a_still_pose_keep_the_guide() {
    let mut inst = open(&doc("H", |_| ()));
    commands(&mut inst);
    let before = glyphs(&inst).unwrap();
    assert!(inst.set_text("run", "HHH"));
    let after = glyphs(&inst).unwrap();
    assert!(close(after[0], before[0]) && close(after[3], 100.0) && after[2] > before[2] + 20.0);
    assert!(
        commands(&mut inst)
            .iter()
            .any(|c| matches!(c, Command::UpdatePath { .. }))
    );
    assert!(
        !commands(&mut inst)
            .iter()
            .any(|c| matches!(c, Command::UpdatePath { .. }))
    );
    // Seeking to the base pose lays the text out again without sending it.
    assert!(inst.seek(None, 0.0));
    assert!(close(glyphs(&inst).unwrap()[3], 100.0));
    assert!(
        !commands(&mut inst)
            .iter()
            .any(|c| matches!(c, Command::UpdatePath { .. }))
    );
}

/// Adds an animation of one second that keys `property` of object `id` from `from` to `to`.
fn animate(d: &mut Value, id: u32, property: &str, from: f32, to: f32) {
    let objects = d["objects"].as_array_mut().unwrap();
    let base = 100 + objects.len();
    objects.extend([
        json!({"type": "Animation", "id": base, "duration": 1, "loop": "loop"}),
        json!({"type": "KeyedProperty", "id": base + 1, "parentId": base, "objectId": id, "property": property}),
        json!({"type": "Keyframe", "id": base + 2, "parentId": base + 1, "time": 0, "value": from}),
        json!({"type": "Keyframe", "id": base + 3, "parentId": base + 1, "time": 1, "value": to}),
    ]);
}

fn updates(inst: &mut Instance) -> usize {
    (commands(inst).iter())
        .filter(|c| matches!(c, Command::UpdatePath { .. }))
        .count()
}

#[test]
fn text_and_guide_that_move_together_send_no_outlines() {
    let d = doc("HHH", |d| {
        let objects = d["objects"].as_array_mut().unwrap();
        objects.insert(2, json!({"type": "Group", "id": 9, "parentId": 1}));
        objects[3]["parentId"] = json!(9);
        objects[7]["parentId"] = json!(9);
        animate(d, 9, "rotation", 0.0, 2.0);
    });
    let mut inst = open(&d);
    commands(&mut inst);
    for step in 1..20 {
        assert!(inst.seek(Some(0), step as f32 / 20.0));
        assert_eq!(updates(&mut inst), 0, "step {step}");
    }
    // The guide alone moving does send them.
    let mut inst = open(&doc("HHH", |d| animate(d, 3, "y", 100.0, 150.0)));
    commands(&mut inst);
    assert!(inst.seek(Some(0), 0.5));
    assert!(updates(&mut inst) > 0);
    assert!(close(glyphs(&inst).unwrap()[3], 125.0));
    // Reset puts the guide, the words and the text back.
    let before = glyphs(&open(&doc("HHH", |_| ()))).unwrap();
    assert!(inst.set_text("run", "H"));
    inst.reset();
    let after = glyphs(&inst).unwrap();
    assert!(
        (0..4).all(|i| close(after[i], before[i])),
        "{after:?} {before:?}"
    );
}

#[test]
fn text_follows_a_guide_that_a_constraint_or_a_component_places() {
    let d = doc("HHH", |d| {
        let objects = d["objects"].as_array_mut().unwrap();
        objects.push(json!({"type": "Group", "id": 20, "parentId": 1, "x": 90, "y": 160}));
        objects.push(
            json!({"type": "TransformConstraint", "id": 21, "parentId": 3,
            "constraintTargetId": 20, "copyX": true, "copyY": true}),
        );
    });
    let [x0, _, _, y1] = glyphs(&open(&d)).unwrap();
    assert!(close(x0, 90.0) && close(y1, 160.0), "{x0} {y1}");

    // The same artboard inside another one draws the same outlines.
    let mut nested = doc("HHH", |_| ());
    let own = commands(&mut open(&nested));
    let objects = nested["objects"].as_array_mut().unwrap();
    objects.insert(
        0,
        json!({"type": "Artboard", "id": 30, "width": 200, "height": 200}),
    );
    objects.push(json!({"type": "ComponentInstance", "id": 31, "parentId": 30, "artboardId": 1}));
    let inside = commands(&mut open(&nested));
    let outlines = |list: &[Command]| -> Vec<Path> {
        (list.iter())
            .filter_map(|c| match c {
                Command::DefinePath { path, .. } if path.verbs.len() > 5 => Some(path.clone()),
                _ => None,
            })
            .collect()
    };
    assert!(!outlines(&own).is_empty());
    assert_eq!(outlines(&inside), outlines(&own));
}

#[test]
fn many_letters_on_a_huge_guide_cost_one_layout_not_one_per_pose() {
    const POINTS: usize = 60_000;
    let time = |letters: usize| {
        let d = doc(&"H".repeat(letters), |d| {
            d["objects"][6]["textPathOffset"] = json!(0.5);
            animate(d, 7, "opacity", 0.0, 1.0);
            let objects = d["objects"].as_array_mut().unwrap();
            objects.retain(|o| ![5, 6].contains(&o["id"].as_u64().unwrap()));
            objects.extend((0..POINTS).map(
                |i| json!({"type": "Vertex", "id": 1_000 + i, "parentId": 4, "x": i, "y": i % 2}),
            ));
        });
        let mut inst = open(&d);
        assert!(inst.seek(Some(0), 0.0));
        let start = std::time::Instant::now();
        for step in 1..15 {
            assert!(inst.seek(Some(0), step as f32 / 15.0));
        }
        start.elapsed().as_secs_f32()
    };
    // Each pose laid the letters out again, and each letter searched the guide from its start.
    let (one, many) = (time(1), time(2_000));
    println!("{many} s against {one} s");
    assert!(many < 2.0 * one + 0.5, "{many} s against {one} s");
}
