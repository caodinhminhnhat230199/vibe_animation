//! Format 1.8 Components (`ComponentInstance`) and ViewModel data binding tests (T-27).

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;
use std::sync::Arc;

use vbie_draw::{Command as DrawCmd, Encoder};
use vbie_runtime::{
    File, Fit, Instance, MAX_COMPONENT_DEPTH, MAX_COMPONENT_INSTANCES, PointerKind, RuntimeError,
    Viewport, vm_properties_json,
};
use vbie_schema::ViewModelKind;

fn card_fixture_json() -> String {
    r##"{
  "format": "vbie",
  "version": { "major": 1, "minor": 8 },
  "minRuntime": { "major": 1, "minor": 8 },
  "objects": [
    { "type": "Artboard", "id": 1, "name": "Main", "width": 300, "height": 120 },
    { "type": "Shape", "id": 2, "parentId": 1, "name": "Bg", "x": 150, "y": 60 },
    { "type": "Rect", "id": 3, "parentId": 2, "width": 300, "height": 120 },
    { "type": "Fill", "id": 4, "parentId": 2 },
    { "type": "SolidColor", "id": 5, "parentId": 4, "color": "#FF111827" },
    { "type": "ComponentInstance", "id": 10, "parentId": 1, "name": "left", "artboardId": 100, "stateMachineName": "CardSM", "x": 10, "y": 10 },
    { "type": "ComponentInstance", "id": 11, "parentId": 1, "name": "right", "artboardId": 100, "stateMachineName": "CardSM", "x": 150, "y": 10 },
    { "type": "ViewModelOverride", "id": 12, "parentId": 11, "vmPropertyId": 201, "stringValue": "PRO" },
    { "type": "ViewModelOverride", "id": 13, "parentId": 11, "vmPropertyId": 202, "colorDefault": "#FFEF4444" },
    { "type": "ViewModelOverride", "id": 14, "parentId": 11, "vmPropertyId": 203, "numberValue": 1.5 },

    { "type": "ViewModel", "id": 200, "name": "CardVM" },
    { "type": "ViewModelProperty", "id": 201, "parentId": 200, "name": "label", "vmKind": "string", "stringValue": "FREE" },
    { "type": "ViewModelProperty", "id": 202, "parentId": 200, "name": "accent", "vmKind": "color", "colorDefault": "#FF3B82F6" },
    { "type": "ViewModelProperty", "id": 203, "parentId": 200, "name": "scale", "vmKind": "number", "numberValue": 1.0 },
    { "type": "ViewModelProperty", "id": 204, "parentId": 200, "name": "active", "vmKind": "boolean", "boolDefault": false },
    { "type": "ViewModelProperty", "id": 205, "parentId": 200, "name": "ping", "vmKind": "trigger" },
    { "type": "ViewModelProperty", "id": 206, "parentId": 200, "name": "mode", "vmKind": "enumKind", "enumValues": "idle,hover,done", "numberValue": 0 },

    { "type": "Artboard", "id": 100, "name": "Card", "width": 100, "height": 80, "viewModelId": 200 },
    { "type": "Shape", "id": 101, "parentId": 100, "name": "CardBox", "x": 50, "y": 40 },
    { "type": "PropertyBinding", "id": 102, "parentId": 101, "vmPropertyId": 203, "targetProperty": "scaleX", "bindingDir": "vmToTarget" },
    { "type": "Rect", "id": 103, "parentId": 101, "width": 100, "height": 80 },
    { "type": "Fill", "id": 104, "parentId": 101 },
    { "type": "SolidColor", "id": 105, "parentId": 104, "color": "#FF000000" },
    { "type": "PropertyBinding", "id": 106, "parentId": 105, "vmPropertyId": 202, "targetProperty": "color", "bindingDir": "vmToTarget" },

    { "type": "Event", "id": 300, "name": "cardClicked" },
    { "type": "Event", "id": 301, "name": "spacePressed" },
    { "type": "Animation", "id": 310, "name": "Idle", "duration": 1, "loop": "oneShot" },
    { "type": "KeyedProperty", "id": 312, "parentId": 310, "objectId": 101, "property": "x" },
    { "type": "Keyframe", "id": 313, "parentId": 312, "time": 0, "value": 50 },
    { "type": "Animation", "id": 311, "name": "Active", "duration": 1, "loop": "oneShot" },
    { "type": "KeyedProperty", "id": 314, "parentId": 311, "objectId": 101, "property": "x" },
    { "type": "Keyframe", "id": 315, "parentId": 314, "time": 0, "value": 55 },
    { "type": "StateMachine", "id": 320, "name": "CardSM" },
    { "type": "BoolInput", "id": 321, "parentId": 320, "name": "on", "boolValue": false },
    { "type": "TriggerInput", "id": 322, "parentId": 320, "name": "pulse" },
    { "type": "PropertyBinding", "id": 323, "parentId": 100, "vmPropertyId": 204, "targetProperty": "input:on", "bindingDir": "twoWay" },
    { "type": "PropertyBinding", "id": 324, "parentId": 100, "vmPropertyId": 205, "targetProperty": "input:pulse", "bindingDir": "vmToTarget" },
    { "type": "StateMachineLayer", "id": 330, "parentId": 320, "name": "Base" },
    { "type": "EntryState", "id": 331, "parentId": 330 },
    { "type": "AnimationState", "id": 332, "parentId": 330, "animationId": 310 },
    { "type": "AnimationState", "id": 333, "parentId": 330, "animationId": 311 },
    { "type": "StateTransition", "id": 334, "parentId": 331, "targetId": 332, "duration": 0 },
    { "type": "StateTransition", "id": 335, "parentId": 332, "targetId": 333, "duration": 0 },
    { "type": "TriggerCondition", "id": 336, "parentId": 335, "inputId": 322 },
    { "type": "Listener", "id": 340, "parentId": 320, "targetId": 101, "pointerEvent": "down" },
    { "type": "ListenerBoolChange", "id": 341, "parentId": 340, "inputId": 321, "boolChange": "setTrue" },
    { "type": "ListenerFireEvent", "id": 342, "parentId": 340, "eventId": 300 },
    { "type": "KeyboardListener", "id": 345, "parentId": 320, "keyCode": "Space", "keyEvent": "down" },
    { "type": "ListenerFireEvent", "id": 346, "parentId": 345, "eventId": 301 }
  ]
}"##.to_owned()
}

#[test]
fn component_instancing_disjoint_paths_and_vm_overrides() {
    let file = Arc::new(File::from_json(card_fixture_json().as_bytes()).unwrap());
    let mut inst = Instance::new(file, Some("Main"), None).unwrap();

    let props = inst.vm_properties();
    assert!(
        props
            .iter()
            .any(|p| p.name == "left.label" && p.string_val == "FREE")
    );
    assert!(
        props
            .iter()
            .any(|p| p.name == "right.label" && p.string_val == "PRO")
    );
    assert_eq!(inst.vm_get_string("left.label"), Some("FREE"));
    assert_eq!(inst.vm_get_string("right.label"), Some("PRO"));
    assert_eq!(inst.vm_get_color("left.accent"), Some(0xFF3B_82F6));
    assert_eq!(inst.vm_get_color("right.accent"), Some(0xFFEF_4444));
    assert_eq!(inst.vm_get_number("right.scale"), Some(1.5));

    let json = vm_properties_json(&props);
    assert!(json.contains("\"name\":\"right.label\""));
    assert!(json.contains("\"enumValues\":[\"idle\",\"hover\",\"done\"]"));

    // Setter/getter round-trips + invalid input handling
    assert!(inst.vm_set_string("left.label", "STARTER"));
    assert_eq!(inst.vm_get_string("left.label"), Some("STARTER"));
    assert!(inst.vm_set_string("left.mode", "hover"));
    assert_eq!(inst.vm_get_number("left.mode"), Some(1.0));
    assert_eq!(inst.vm_get_string("left.mode"), Some("hover"));
    assert!(inst.vm_set_number("left.mode", 2.0));
    assert_eq!(inst.vm_get_string("left.mode"), Some("done"));
    assert!(!inst.vm_set_string("left.mode", "unknown"));
    assert!(!inst.vm_set_number("left.scale", f32::NAN));
    assert!(!inst.vm_set_bool("missing.flag", true));
    assert_eq!(
        props.iter().find(|p| p.name == "left.mode").map(|p| p.kind),
        Some(ViewModelKind::EnumKind)
    );

    // Draw list emits strictly disjoint DefinePath ids for parent and both child components.
    let mut enc = Encoder::new();
    let view = Viewport {
        width: 300.0,
        height: 120.0,
        fit: Fit::Contain,
    };
    inst.draw(view, &mut enc);
    let mut defined_ids = Vec::new();
    for op in vbie_draw::decode(enc.as_bytes()).unwrap() {
        if let DrawCmd::DefinePath { id, .. } = op {
            defined_ids.push(id);
        }
    }
    let unique: HashSet<u32> = defined_ids.iter().copied().collect();
    assert_eq!(defined_ids.len(), 3, "1 parent path + 2 child paths");
    assert_eq!(unique.len(), 3, "disjoint path IDs across instances");

    // Invalidate resends all 3 DefinePaths cleanly.
    inst.invalidate_paths();
    inst.draw(view, &mut enc);
    let re_defined = vbie_draw::decode(enc.as_bytes())
        .unwrap()
        .into_iter()
        .filter(|op| matches!(op, DrawCmd::DefinePath { .. }))
        .count();
    assert_eq!(re_defined, 3);
}

#[test]
fn component_pointer_key_two_way_vm_and_reset() {
    let file = Arc::new(File::from_json(card_fixture_json().as_bytes()).unwrap());
    let mut inst = Instance::new(file, Some("Main"), None).unwrap();
    let view = Viewport {
        width: 300.0,
        height: 120.0,
        fit: Fit::Contain,
    };
    let mut enc = Encoder::new();
    inst.draw(view, &mut enc);

    // Click inside right CardBox (child placed at x=150, y=10; box 0..100 x 0..80 -> artboard 200, 50).
    assert!(inst.pointer(PointerKind::Down, 200.0, 50.0));
    inst.advance(0.05);
    let evs: Vec<_> = inst
        .drain_events()
        .into_iter()
        .map(|e| e.name.to_string())
        .collect();
    assert_eq!(evs, vec!["cardClicked"]);
    // Two-way binding reflects SM bool `on` back into right.active while left.active remains false.
    assert_eq!(inst.vm_get_bool("right.active"), Some(true));
    assert_eq!(inst.vm_get_bool("left.active"), Some(false));

    // Keyboard forwards to both nested SM components and bubbles both events.
    assert!(inst.key("Space", true));
    let key_evs: Vec<_> = inst
        .drain_events()
        .into_iter()
        .map(|e| e.name.to_string())
        .collect();
    assert_eq!(key_evs, vec!["spacePressed", "spacePressed"]);

    // Trigger via ViewModel propagates to SM Transition
    assert!(inst.vm_fire_trigger("left.ping"));
    inst.advance(0.05);

    // Reset restores ViewModel defaults + per-instance overrides
    inst.reset();
    assert_eq!(inst.vm_get_bool("right.active"), Some(false));
    assert_eq!(inst.vm_get_string("right.label"), Some("PRO"));
}

#[test]
fn component_cycle_and_budget_limits_are_enforced() {
    // 1. Direct & indirect cycle
    let cyclic = r#"{
  "format": "vbie",
  "version": { "major": 1, "minor": 8 },
  "minRuntime": { "major": 1, "minor": 8 },
  "objects": [
    { "type": "Artboard", "id": 1, "name": "A", "width": 100, "height": 100 },
    { "type": "Artboard", "id": 2, "name": "B", "width": 100, "height": 100 },
    { "type": "ComponentInstance", "id": 3, "parentId": 1, "artboardId": 2 },
    { "type": "ComponentInstance", "id": 4, "parentId": 2, "artboardId": 1 }
  ]
}"#;
    let file = Arc::new(File::from_json(cyclic.as_bytes()).unwrap());
    assert!(matches!(
        Instance::new(file, None, None),
        Err(RuntimeError::ComponentCycle)
    ));

    // 2. Depth > MAX_COMPONENT_DEPTH (16)
    let mut objs = Vec::new();
    for level in 0..=(MAX_COMPONENT_DEPTH + 1) {
        let id = (level + 1) * 10;
        objs.push(format!(
            r#"{{"type":"Artboard","id":{id},"name":"L{level}","width":10,"height":10}}"#
        ));
        if level > 0 {
            let pid = level * 10;
            objs.push(format!(
                r#"{{"type":"ComponentInstance","id":{},"parentId":{pid},"artboardId":{id}}}"#,
                id + 1
            ));
        }
    }
    let deep_json = format!(
        r#"{{"format":"vbie","version":{{"major":1,"minor":8}},"minRuntime":{{"major":1,"minor":8}},"objects":[{}]}}"#,
        objs.join(",")
    );
    let deep_file = Arc::new(File::from_json(deep_json.as_bytes()).unwrap());
    assert!(matches!(
        Instance::new(deep_file, None, None),
        Err(RuntimeError::ComponentBudget)
    ));

    // 3. Fanout > MAX_COMPONENT_INSTANCES (256)
    let mut fan_objs = vec![
        r#"{"type":"Artboard","id":1,"name":"Main","width":100,"height":100}"#.to_owned(),
        r#"{"type":"Artboard","id":2,"name":"Leaf","width":10,"height":10}"#.to_owned(),
    ];
    for i in 0..=(MAX_COMPONENT_INSTANCES) {
        fan_objs.push(format!(
            r#"{{"type":"ComponentInstance","id":{},"parentId":1,"artboardId":2}}"#,
            100 + i
        ));
    }
    let fan_json = format!(
        r#"{{"format":"vbie","version":{{"major":1,"minor":8}},"minRuntime":{{"major":1,"minor":8}},"objects":[{}]}}"#,
        fan_objs.join(",")
    );
    let fan_file = Arc::new(File::from_json(fan_json.as_bytes()).unwrap());
    assert!(matches!(
        Instance::new(fan_file, None, None),
        Err(RuntimeError::ComponentBudget)
    ));
}
