//! Editor authoring and queries for Components and ViewModels (T-27).

#![allow(clippy::unwrap_used)]

use vbie_editor_core::{Editor, parse_commands, parse_query};

#[test]
fn authoring_components_viewmodels_and_play_vm() {
    let mut ed = Editor::new();
    let cmds = parse_commands(
        r##"[
          { "op": "create", "object": { "id": 100, "type": "Artboard", "props": { "name": "Card", "width": 80, "height": 40 } } },
          { "op": "create", "object": { "id": 101, "type": "Shape", "parentId": 100, "props": { "name": "Pill", "x": 40, "y": 20 } } },
          { "op": "create", "object": { "id": 102, "type": "Rect", "parentId": 101, "props": { "width": 80, "height": 40 } } },
          { "op": "create", "object": { "id": 103, "type": "Fill", "parentId": 101 } },
          { "op": "create", "object": { "id": 104, "type": "SolidColor", "parentId": 103, "props": { "color": "#FF2563EB" } } },
          { "op": "create", "object": { "id": 200, "type": "ViewModel", "props": { "name": "CardVM" } } },
          { "op": "create", "object": { "id": 201, "type": "ViewModelProperty", "parentId": 200, "props": { "name": "scale", "vmKind": "number", "numberValue": 1.0 } } },
          { "op": "create", "object": { "id": 202, "type": "ViewModelProperty", "parentId": 200, "props": { "name": "accent", "vmKind": "color", "colorDefault": "#FF2563EB" } } },
          { "op": "create", "object": { "id": 203, "type": "ViewModelProperty", "parentId": 200, "props": { "name": "title", "vmKind": "string", "stringValue": "OK" } } },
          { "op": "create", "object": { "id": 204, "type": "ViewModelProperty", "parentId": 200, "props": { "name": "enabled", "vmKind": "boolean", "boolDefault": true } } },
          { "op": "create", "object": { "id": 205, "type": "ViewModelProperty", "parentId": 200, "props": { "name": "ping", "vmKind": "trigger" } } },
          { "op": "set", "id": 100, "key": "viewModelId", "value": 200 },
          { "op": "create", "object": { "id": 105, "type": "PropertyBinding", "parentId": 101, "props": { "vmPropertyId": 201, "targetProperty": "scaleX", "bindingDir": "vmToTarget" } } },
          { "op": "create", "object": { "id": 106, "type": "PropertyBinding", "parentId": 104, "props": { "vmPropertyId": 202, "targetProperty": "color", "bindingDir": "vmToTarget" } } },
          { "op": "create", "object": { "id": 300, "type": "ComponentInstance", "parentId": 1, "props": { "name": "cardA", "artboardId": 100, "x": 20, "y": 30 } } },
          { "op": "create", "object": { "id": 301, "type": "ViewModelOverride", "parentId": 300, "props": { "vmPropertyId": 203, "stringValue": "BUY" } } },
          { "op": "create", "object": { "id": 400, "type": "Animation", "props": { "name": "Idle", "duration": 1.0 } } },
          { "op": "create", "object": { "id": 401, "type": "KeyedProperty", "parentId": 400, "props": { "objectId": 300, "property": "x" } } },
          { "op": "create", "object": { "id": 402, "type": "Keyframe", "parentId": 401, "props": { "time": 0, "value": 20 } } },
          { "op": "create", "object": { "id": 410, "type": "StateMachine", "props": { "name": "RootSM" } } },
          { "op": "create", "object": { "id": 411, "type": "StateMachineLayer", "parentId": 410, "props": { "name": "L1" } } },
          { "op": "create", "object": { "id": 412, "type": "EntryState", "parentId": 411, "props": { "x": 40, "y": 40 } } },
          { "op": "create", "object": { "id": 413, "type": "AnimationState", "parentId": 411, "props": { "animationId": 400, "x": 160, "y": 40 } } },
          { "op": "create", "object": { "id": 414, "type": "StateTransition", "parentId": 412, "props": { "targetId": 413, "duration": 0 } } }
        ]"##,
    )
    .unwrap();
    ed.apply(&cmds).unwrap();

    let comps = ed
        .query(&parse_query(r#"{"query":"components"}"#).unwrap())
        .unwrap();
    assert_eq!(comps["artboards"].as_array().unwrap().len(), 2);
    assert_eq!(comps["instances"].as_array().unwrap().len(), 1);
    assert_eq!(comps["instances"][0]["overrides"][0]["stringValue"], "BUY");

    let vms = ed
        .query(&parse_query(r#"{"query":"viewModels"}"#).unwrap())
        .unwrap();
    assert_eq!(
        vms["viewModels"][0]["properties"].as_array().unwrap().len(),
        5
    );
    assert_eq!(vms["bindings"].as_array().unwrap().len(), 2);

    // Tree query includes ComponentInstance under Artboard 1.
    let tree = ed
        .query(&parse_query(r#"{"query":"tree"}"#).unwrap())
        .unwrap();
    assert_eq!(tree["children"][0]["type"], "ComponentInstance");

    // Live play VM methods work during preview session.
    ed.play_start(410).unwrap();
    assert!(ed.play_vm_properties().unwrap().contains("cardA.title"));
    assert!(ed.play_vm_set_string("cardA.title", "UPDATED").unwrap());
    assert!(ed.play_vm_set_number("cardA.scale", 1.25).unwrap());
    assert!(ed.play_vm_set_bool("cardA.enabled", false).unwrap());
    assert!(ed.play_vm_set_color("cardA.accent", 0xFF10_B981).unwrap());
    assert!(ed.play_vm_fire_trigger("cardA.ping").unwrap());
    assert!(ed.play_draw().unwrap() > 0);
}
