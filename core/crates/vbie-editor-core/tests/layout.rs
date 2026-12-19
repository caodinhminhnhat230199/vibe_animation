//! Editor authoring and Query::Layout tests for format 1.8 Auto Layout (T-29).

#![allow(clippy::unwrap_used)]

use vbie_editor_core::{Editor, parse_commands, parse_query};

#[test]
fn changing_layout_padding_repositions_an_already_drawn_artboard() {
    let mut editor =
        Editor::open(include_bytes!("../../../../fixtures/auto-layout.vbie.json")).unwrap();
    editor.draw(None, 0.0).unwrap();
    let bounds = parse_query(r#"{"query":"bounds","ids":[20]}"#).unwrap();
    assert_eq!(editor.query(&bounds).unwrap()["aabb"][0], 20.0);

    let commands = parse_commands(r#"[{"op":"set","id":2,"key":"padLeft","value":48}]"#).unwrap();
    editor.apply(&commands).unwrap();
    assert_eq!(editor.query(&bounds).unwrap()["aabb"][0], 48.0);
}

#[test]
fn authoring_layout_container_and_sizing_queries_cleanly() {
    let mut ed = Editor::new();
    let cmds = parse_commands(
        r#"[
          { "op": "create", "object": { "id": 10, "type": "Group", "parentId": 1, "props": { "name": "Row" } } },
          { "op": "create", "object": { "id": 11, "type": "LayoutContainer", "parentId": 10, "props": { "direction": "row", "gap": 12, "padLeft": 16, "padRight": 16, "alignItems": "center", "justifyContent": "spaceBetween", "layoutWrap": true } } },
          { "op": "create", "object": { "id": 20, "type": "Shape", "parentId": 10, "props": { "name": "Item" } } },
          { "op": "create", "object": { "id": 21, "type": "Rect", "parentId": 20, "props": { "width": 40, "height": 20 } } },
          { "op": "create", "object": { "id": 22, "type": "LayoutSizing", "parentId": 20, "props": { "widthMode": "fill", "heightMode": "hug", "flexGrow": 1, "alignSelf": "stretch" } } }
        ]"#,
    )
    .unwrap();
    ed.apply(&cmds).unwrap();

    let row_layout = ed
        .query(&parse_query(r#"{"query":"layout","id":10}"#).unwrap())
        .unwrap();
    assert_eq!(row_layout["container"]["direction"], "row");
    assert_eq!(row_layout["container"]["gap"], 12.0);
    assert_eq!(row_layout["container"]["justifyContent"], "spaceBetween");
    assert_eq!(row_layout["container"]["layoutWrap"], true);
    assert!(row_layout["sizing"].is_null());

    let item_layout = ed
        .query(&parse_query(r#"{"query":"layout","id":20}"#).unwrap())
        .unwrap();
    assert!(item_layout["container"].is_null());
    assert_eq!(item_layout["sizing"]["widthMode"], "fill");
    assert_eq!(item_layout["sizing"]["heightMode"], "hug");
    assert_eq!(item_layout["sizing"]["flexGrow"], 1.0);
    assert_eq!(item_layout["sizing"]["alignSelf"], "stretch");
}
