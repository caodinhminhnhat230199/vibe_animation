#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use std::path::PathBuf;
use vbie_editor_core::{EditError, Editor, ImportReport, parse_query, svg_commands};

const RECT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect x="10" y="10" width="20" height="10" fill="#ff0000"/></svg>"##;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/svg")
}

fn import(e: &mut Editor, svg: &str) -> Result<ImportReport, EditError> {
    let r = e.import_svg(svg, "SVG", [0.0, 0.0]).map(|(_, r)| r);
    vbie_format::validate(&mut e.document().clone()).unwrap();
    r
}

/// Every object of a nested `create` tree, depth-first.
fn walk<'a>(o: &'a Value, out: &mut Vec<&'a Value>) {
    out.push(o);
    for c in o["children"].as_array().into_iter().flatten() {
        walk(c, out);
    }
}

#[test]
fn rect_becomes_a_centered_points_path() {
    let (cmds, report) = svg_commands(RECT, "Test", 2, 1, [0.0, 0.0]).unwrap();
    let v =
        |id: u32, x: f64, y: f64| json!({"type": "Vertex", "id": id, "props": {"x": x, "y": y}});
    assert_eq!(
        serde_json::to_value(&cmds).unwrap(),
        json!([{"op": "create", "object": {"type": "Group", "id": 2, "parentId": 1,
            "props": {"name": "Test"}, "children": [
            {"type": "Shape", "id": 3, "props": {"name": "Vector", "x": 20.0, "y": 15.0}, "children": [
                {"type": "PointsPath", "id": 4, "props": {"closed": true}, "children": [
                    v(5, -10.0, -5.0), v(6, 10.0, -5.0), v(7, 10.0, 5.0), v(8, -10.0, 5.0)]},
                {"type": "Fill", "id": 9, "children": [
                    {"type": "SolidColor", "id": 10, "props": {"color": "#FFFF0000"}}]}]}]}}])
    );
    assert_eq!(
        serde_json::to_value(&report).unwrap(),
        json!({"width": 100.0, "height": 50.0, "paths": 1, "skipped": {}})
    );
}

#[test]
fn svg_import_matches_goldens() {
    for stem in ["basic", "gradients", "groups", "unsupported"] {
        let svg = std::fs::read_to_string(dir().join(format!("{stem}.svg"))).unwrap();
        let (cmds, report) = svg_commands(&svg, stem, 2, 1, [0.0, 0.0]).unwrap();
        let got = json!({"commands": cmds, "report": report});
        let text = serde_json::to_string_pretty(&got).unwrap() + "\n";
        let golden = dir().join(format!("{stem}.json"));
        if std::env::var_os("VBIE_UPDATE_GOLDEN").is_some() {
            std::fs::write(&golden, &text).unwrap();
        }
        assert_eq!(text, std::fs::read_to_string(&golden).unwrap(), "{stem}");
        Editor::new().apply(&cmds).unwrap();

        if stem == "unsupported" {
            let skipped = json!({"filter": 1, "image": 1, "mask": 1, "pattern": 1, "text": 1});
            assert_eq!(got["report"]["skipped"], skipped);
        }
        if stem == "groups" {
            let mut all = Vec::new();
            walk(&got["commands"][0]["object"], &mut all);
            let clip = all.iter().find(|o| o["type"] == "ClipPath").unwrap();
            let source = all.iter().find(|o| o["id"] == clip["props"]["sourceId"]);
            assert_eq!(source.unwrap()["props"]["name"], "Clip");
            assert_eq!(source.unwrap()["type"], "Shape");
        }
    }
}

#[test]
fn import_is_one_undo_step_and_offsets_the_group() {
    let mut e = Editor::new();
    let (id, report) = e.import_svg(RECT, "Test", [5.0, 6.0]).unwrap();
    assert_eq!((id, report.paths), (2, 1));
    let p = e
        .query(&parse_query(r#"{"query":"props","ids":[2]}"#).unwrap())
        .unwrap();
    let at = |k: &str| p[k]["value"].as_f64().unwrap();
    assert_eq!((at("x"), at("y")), (5.0, 6.0));
    assert!(e.undo().unwrap());
    assert!(!e.can_undo());
    assert_eq!(e.document(), Editor::new().document());
}

#[test]
fn odd_svgs_import_or_fail_cleanly() {
    let ns = r#"xmlns="http://www.w3.org/2000/svg""#;
    let mut e = Editor::new();
    assert_eq!(import(&mut e, "<svg").unwrap_err().code(), "badSvg");

    let r = import(&mut e, &format!(r#"<svg {ns} width="10" height="10"/>"#)).unwrap();
    assert_eq!(r.paths, 0);
    let tree = e
        .query(&parse_query(r#"{"query":"tree"}"#).unwrap())
        .unwrap();
    assert_eq!(tree["children"][0]["children"], json!([]));

    let text = format!(r#"<svg {ns} width="10" height="10"><text>hi</text></svg>"#);
    let r = import(&mut e, &text).unwrap();
    assert_eq!(
        serde_json::to_value(&r.skipped).unwrap(),
        json!({"text": 1})
    );

    let dot = format!(r#"<svg {ns} width="10" height="10"><path d="M0 0" fill="red"/></svg>"#);
    assert_eq!(import(&mut e, &dot).unwrap().paths, 0);

    let zero = format!(
        r#"<svg {ns} width="10" height="10"><g transform="scale(0)"><rect width="5" height="5" fill="red"/></g></svg>"#
    );
    import(&mut e, &zero).unwrap();

    let far = format!(
        r#"<svg {ns} width="10" height="10"><g transform="scale(1e30)"><rect width="1e20" height="1e20" fill="red"/></g></svg>"#
    );
    assert_eq!(import(&mut e, &far).unwrap().paths, 0);

    let huge = format!(
        r#"<svg {ns} viewBox="0 0 1 1" width="100000" height="100000"><rect x="0.25" y="0.25" width="0.5" height="0.5" fill="red"/></svg>"#
    );
    let mut h = Editor::new();
    let (id, r) = h.import_svg(&huge, "Huge", [0.0, 0.0]).unwrap();
    assert_eq!((r.width, r.paths), (100000.0, 1));
    let b = h
        .query(&parse_query(&format!(r#"{{"query":"bounds","ids":[{id}]}}"#)).unwrap())
        .unwrap();
    assert_eq!(b["aabb"], json!([25000.0, 25000.0, 50000.0, 50000.0]));

    let empty = br#"{"format":"vbie","version":{"major":1,"minor":0},"minRuntime":{"major":1,"minor":0},"objects":[]}"#;
    let mut none = Editor::open(empty).unwrap();
    let err = none.import_svg(RECT, "Test", [0.0, 0.0]).unwrap_err();
    assert_eq!(
        (err.code(), err.to_string()),
        ("noArtboard", "the document has no artboard".into())
    );
}
