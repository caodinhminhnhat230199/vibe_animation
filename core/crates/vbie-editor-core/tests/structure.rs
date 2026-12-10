#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};
use vbie_format::Object;
use vbie_schema::{prop_def, type_def};

fn open(name: &str) -> Editor {
    let path = format!(
        "{}/../../../fixtures/{name}.vbie.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

fn run(e: &mut Editor, json: &str) -> Result<Vec<u32>, EditError> {
    e.apply(&parse_commands(json).unwrap())
}

fn op(e: &mut Editor, op: &str, ids: &str) -> Result<Vec<u32>, EditError> {
    run(e, &format!(r#"[{{"op":"{op}","ids":{ids}}}]"#))
}

fn q(e: &mut Editor, json: &str) -> Value {
    e.query(&parse_query(json).unwrap()).unwrap()
}

fn copy(e: &mut Editor, id: u32) -> Value {
    q(e, &format!(r#"{{"query":"copy","ids":[{id}]}}"#))
}

fn paste(e: &mut Editor, clip: &Value) -> Result<Vec<u32>, EditError> {
    let c = json!([{"op": "paste", "parentId": 1, "objects": clip["objects"], "source": clip["source"]}]);
    run(e, &c.to_string())
}

fn prop(e: &mut Editor, id: u32, key: &str) -> Value {
    q(e, &format!(r#"{{"query":"props","ids":[{id}]}}"#))[key]["value"].clone()
}

#[track_caller]
fn near(got: &Value, want: f64) {
    let g = got.as_f64().unwrap();
    assert!((g - want).abs() < 1e-3, "got {g}, want {want}");
}

fn obj(e: &Editor, id: u32) -> Option<&Object> {
    e.document().objects.iter().find(|o| o.id() == id)
}

fn ty(e: &Editor, id: u32) -> &'static str {
    type_def(obj(e, id).unwrap().type_key).unwrap().name
}

fn keys(e: &Editor, id: u32) -> Vec<&'static str> {
    let props = obj(e, id).unwrap().properties.iter();
    props.map(|p| prop_def(p.key).unwrap().name).collect()
}

fn parent(e: &Editor, id: u32) -> Option<u32> {
    obj(e, id).unwrap().parent_id()
}

fn children(e: &Editor, parent: u32) -> Vec<u32> {
    let objects = &e.document().objects;
    let kids = objects.iter().filter(|o| o.parent_id() == Some(parent));
    kids.map(|o| o.id()).collect()
}

fn bounds(e: &mut Editor, id: u32) -> Vec<f64> {
    let b = q(e, &format!(r#"{{"query":"bounds","ids":[{id}]}}"#));
    let corners = b["obb"]["corners"].as_array().unwrap().iter();
    let flat = b["aabb"]
        .as_array()
        .unwrap()
        .iter()
        .chain(corners.flat_map(|c| c.as_array().unwrap()));
    flat.map(|v| v.as_f64().unwrap()).collect()
}

#[track_caller]
fn same(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len());
    got.iter().zip(want).for_each(|(g, w)| near(&json!(g), *w));
}

#[test]
fn group_wraps_siblings_at_the_topmost_slot() {
    let mut e = open("groups");
    let before = e.document().clone();
    let (b17, b22) = (bounds(&mut e, 17), bounds(&mut e, 22));
    assert_eq!(op(&mut e, "group", "[17, 22]"), Ok(vec![41]));
    assert_eq!(ty(&e, 41), "Group");
    assert_eq!(keys(&e, 41), ["id", "parentId", "name"]);
    assert_eq!(parent(&e, 41), Some(1));
    assert_eq!(prop(&mut e, 41, "name"), json!("Group 1"));
    assert_eq!(children(&e, 1), [2, 8, 41, 26]);
    assert_eq!(children(&e, 41), [17, 22]);
    same(&bounds(&mut e, 17), &b17);
    same(&bounds(&mut e, 22), &b22);
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);
}

#[test]
fn group_across_parents_keeps_world() {
    let mut e = open("groups");
    let (b4, b13) = (bounds(&mut e, 4), bounds(&mut e, 13));
    assert_eq!(op(&mut e, "group", "[4, 13]"), Ok(vec![41]));
    assert_eq!(parent(&e, 41), Some(8));
    assert_eq!(children(&e, 8), [9, 41]);
    assert_eq!(children(&e, 41), [4, 13]);
    same(&bounds(&mut e, 4), &b4);
    same(&bounds(&mut e, 13), &b13);
}

#[test]
fn group_errors() {
    let mut e = open("groups");
    let err = op(&mut e, "group", "[]").unwrap_err();
    assert_eq!(err.code(), "badCommand");
    assert_eq!(
        err.to_string(),
        "bad command: group needs at least one node"
    );
    let err = op(&mut e, "group", "[5]").unwrap_err();
    assert_eq!(err.code(), "notTransformable");
    assert!(!e.can_undo());
}

#[test]
fn ungroup_lifts_children_keeping_world() {
    let mut e = open("groups");
    let b4 = bounds(&mut e, 4);
    assert_eq!(op(&mut e, "ungroup", "[3]"), Ok(vec![]));
    assert_eq!(parent(&e, 4), Some(2));
    assert_eq!(children(&e, 2), [4]);
    assert!(obj(&e, 3).is_none());
    same(&bounds(&mut e, 4), &b4);
    near(&prop(&mut e, 4, "rotation"), 0.3);

    assert_eq!(op(&mut e, "ungroup", "[8]"), Ok(vec![]));
    assert_eq!(children(&e, 1), [2, 9, 13, 17, 22, 26]);
    near(&prop(&mut e, 9, "x"), 300.0);
    near(&prop(&mut e, 9, "y"), 100.0);
    near(&prop(&mut e, 13, "x"), 320.0);
    near(&prop(&mut e, 13, "y"), 100.0);

    let mut fresh = open("groups");
    assert_eq!(op(&mut fresh, "ungroup", "[9]"), Ok(vec![]));
    assert_eq!(op(&mut fresh, "ungroup", "[999]"), Ok(vec![]));
    assert!(!fresh.can_undo());
}

#[test]
fn ungroup_nested_and_repeated_ids() {
    let mut e = open("groups");
    let b4 = bounds(&mut e, 4);
    assert_eq!(op(&mut e, "ungroup", "[2, 3, 2]"), Ok(vec![]));
    assert_eq!(parent(&e, 4), Some(1));
    assert!(obj(&e, 2).is_none() && obj(&e, 3).is_none());
    same(&bounds(&mut e, 4), &b4);
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), open("groups").document());
}

#[test]
fn duplicate_copies_subtrees_above_originals() {
    let mut e = open("bounce");
    let before = e.document().clone();
    assert_eq!(op(&mut e, "duplicate", "[2]"), Ok(vec![14]));
    assert_eq!(ty(&e, 14), "Shape");
    assert_eq!(parent(&e, 14), Some(1));
    assert_eq!(prop(&mut e, 14, "name"), json!("Box"));
    near(&prop(&mut e, 14, "x"), 100.0);
    near(&prop(&mut e, 14, "y"), 40.0);
    assert_eq!(
        [ty(&e, 15), ty(&e, 16), ty(&e, 17)],
        ["Rect", "Fill", "SolidColor"]
    );
    assert_eq!(prop(&mut e, 17, "color"), json!("#FF3B5BDB"));
    assert_eq!(children(&e, 1), [2, 14]);
    assert_eq!(e.document().objects.len(), 17);
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);

    let mut g = open("groups");
    assert_eq!(op(&mut g, "duplicate", "[2]"), Ok(vec![41]));
    assert_eq!(children(&g, 1), [2, 41, 8, 17, 22, 26]);
    assert_eq!(g.document().objects.len(), 46);
    assert_eq!(
        op(&mut g, "duplicate", "[5]").unwrap_err().code(),
        "notTransformable"
    );
}

#[test]
fn duplicate_several_keeps_each_copy_above_its_original() {
    let mut g = open("groups");
    assert_eq!(op(&mut g, "duplicate", "[22, 2, 9]"), Ok(vec![41, 47, 51]));
    assert_eq!(children(&g, 1), [2, 41, 8, 17, 22, 51, 26]);
    assert_eq!(children(&g, 8), [9, 47, 13]);
}

#[test]
fn duplicate_remaps_references_between_roots() {
    let mut e = open("clip");
    assert_eq!(op(&mut e, "duplicate", "[119, 117]"), Ok(vec![134, 136]));
    let clip = children(&e, 136)
        .into_iter()
        .find(|&k| ty(&e, k) == "ClipPath");
    assert_eq!(prop(&mut e, clip.unwrap(), "sourceId"), json!(134));
}

#[test]
fn copy_query_shape() {
    let mut e = open("clip");
    let c = copy(&mut e, 112);
    assert_eq!(c["vbie"], json!("nodes"));
    assert_eq!(c["version"], json!(1));
    assert_eq!(c["objects"].as_array().unwrap().len(), 1);
    let o = &c["objects"][0];
    assert_eq!(o["type"], json!("Shape"));
    assert_eq!(o["id"], json!(112));
    near(&o["props"]["x"], 250.0);
    near(&o["props"]["y"], 60.0);
    assert!(o.get("parentId").is_none());
    let kids = o["children"].as_array().unwrap();
    let types: Vec<&Value> = kids.iter().map(|k| &k["type"]).collect();
    assert_eq!(
        types,
        [&json!("Ellipse"), &json!("ClipPath"), &json!("Fill")]
    );
    assert_eq!(kids[1]["props"]["sourceId"], json!(112));
    let paint = kids[2]["children"].as_array().unwrap();
    assert_eq!(paint.len(), 1);
    assert_eq!(paint[0]["type"], json!("SolidColor"));
    assert_eq!(paint[0]["props"]["color"], json!("#FFE8590C"));
}

#[test]
fn copy_and_paste_keep_world_position() {
    let mut e = open("groups");
    let before = e.document().clone();
    let clip = copy(&mut e, 4);
    assert_eq!(paste(&mut e, &clip), Ok(vec![41]));
    assert_eq!(parent(&e, 41), Some(1));
    let (b4, b41) = (bounds(&mut e, 4), bounds(&mut e, 41));
    same(&b41, &b4);
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);
}

#[test]
fn copy_and_paste_keep_the_z_order() {
    let mut e = Editor::new();
    let add = |r: &str| format!(r#"[{{"op":"addShape","parentId":1,"kind":"rect","rect":{r}}}]"#);
    assert_eq!(run(&mut e, &add("[0,0,50,50]")), Ok(vec![2]));
    assert_eq!(run(&mut e, &add("[25,25,50,50]")), Ok(vec![6]));
    let clip = q(&mut e, r#"{"query":"copy","ids":[6, 2]}"#);
    assert_eq!(clip["objects"][0]["id"], json!(2));
    assert_eq!(paste(&mut e, &clip), Ok(vec![10, 14]));
    let hit = q(&mut e, r#"{"query":"hitTest","x":40,"y":40}"#);
    assert_eq!(hit, json!([14]));
}

#[test]
fn paste_remaps_keeps_or_drops_references() {
    let mut e = open("clip");
    e.set_clip_source("clip-doc");
    let before = e.document().clone();
    let c112 = copy(&mut e, 112);
    assert_eq!(c112["source"], json!("clip-doc"));
    assert_eq!(paste(&mut e, &c112), Ok(vec![134]));
    assert_eq!(ty(&e, 136), "ClipPath");
    assert_eq!(prop(&mut e, 136, "sourceId"), json!(134));
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);
    assert_eq!(paste(&mut e, &c112), Ok(vec![134]));

    let c119 = copy(&mut e, 119);
    let g = paste(&mut e, &c119).unwrap()[0];
    let clip = children(&e, g)
        .into_iter()
        .find(|&k| ty(&e, k) == "ClipPath");
    assert_eq!(prop(&mut e, clip.unwrap(), "sourceId"), json!(117));

    run(&mut e, r#"[{"op":"delete","id":117}]"#).unwrap();
    let g = paste(&mut e, &c119).unwrap()[0];
    let kids = children(&e, g);
    assert_eq!(kids.len(), 1);
    assert_eq!(ty(&e, kids[0]), "Shape");

    let bad = r#"[{"op":"paste","parentId":1,"objects":[{"type":"Shape","colour":1}]}]"#;
    assert_eq!(parse_commands(bad).unwrap_err().code(), "badCommand");
}

#[test]
fn paste_binds_outside_references_only_from_the_same_source() {
    let clip_path = |e: &mut Editor, source: &str| {
        let mut c = copy(e, 119);
        c["source"] = json!(source);
        let g = paste(e, &c).unwrap()[0];
        children(e, g).into_iter().find(|&k| ty(e, k) == "ClipPath")
    };
    let mut e = open("clip");
    let c = clip_path(&mut e, "");
    assert_eq!(c, None);
    e.set_clip_source("a");
    let c = clip_path(&mut e, "a").unwrap();
    assert_eq!(prop(&mut e, c, "sourceId"), json!(117));
    assert_eq!(clip_path(&mut e, "b"), None);
    e.set_clip_source("");
    assert_eq!(clip_path(&mut e, ""), None);
}

#[test]
fn paste_index_and_bad_clips() {
    let mut e = open("bounce");
    let objects =
        r#"[{"type":"Shape","id":7,"props":{"name":"A"}},{"type":"Shape","props":{"name":"B"}}]"#;
    let c = format!(r#"[{{"op":"paste","parentId":1,"index":0,"objects":{objects}}}]"#);
    assert_eq!(run(&mut e, &c), Ok(vec![14, 15]));
    assert_eq!(children(&e, 1), [14, 15, 2]);
    let child = r#"[{"op":"paste","parentId":1,"objects":[{"type":"Shape","children":[{"type":"Rect","parentId":2}]}]}]"#;
    assert_eq!(run(&mut e, child).unwrap_err().code(), "badCommand");
}

#[test]
fn paste_prunes_a_long_reference_chain_in_linear_time() {
    // ClipPath i needs i+1; the last one needs an id outside the clip, so the whole chain drops.
    let n = 10_000u32;
    let mut kids: Vec<Value> = (1..=n)
        .map(|i| {
            let t = if i == n { 99_999 } else { i + 1 };
            json!({"type": "ClipPath", "id": i, "props": {"sourceId": t}})
        })
        .collect();
    kids.push(json!({"type": "ClipPath", "id": n + 1, "props": {"sourceId": 0}}));
    let clip = json!({"objects": [{"type": "Shape", "id": 0, "children": kids}], "source": ""});
    let mut e = Editor::new();
    let start = std::time::Instant::now();
    let roots = paste(&mut e, &clip).unwrap();
    assert!(start.elapsed().as_secs_f64() < 1.0, "{:?}", start.elapsed());
    assert_eq!(roots.len(), 1);
    let kids = children(&e, roots[0]);
    assert_eq!(kids.len(), 1);
    assert_eq!(prop(&mut e, kids[0], "sourceId"), json!(roots[0]));
}
