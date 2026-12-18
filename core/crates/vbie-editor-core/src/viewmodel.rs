//! Read-only ComponentInstance & ViewModel queries for the editor inspector.

use serde_json::{Value as Json, json};
use vbie_format::{Object, Value, value_to_json};
use vbie_schema::{BindingDir, ViewModelKind, prop_def, props, type_def, types};

use crate::EditDocument;

fn str_prop(o: &Object, key: u16) -> &str {
    match o.get(key) {
        Some(Value::String(s)) => s.as_str(),
        _ => "",
    }
}

fn float_prop(o: &Object, key: u16, default: f32) -> f32 {
    match o.get(key) {
        Some(Value::Float(v)) => *v,
        _ => default,
    }
}

pub(crate) fn components(doc: &EditDocument, active_board_id: Option<u32>) -> Json {
    let objs = &doc.document().objects;
    let active = active_board_id.or_else(|| {
        objs.iter()
            .find(|o| o.type_key == types::ARTBOARD)
            .map(Object::id)
    });
    let artboards: Vec<Json> = objs
        .iter()
        .filter(|o| o.type_key == types::ARTBOARD)
        .map(|a| {
            json!({
                "id": a.id(),
                "name": str_prop(a, props::NAME),
                "width": float_prop(a, props::WIDTH, 0.0),
                "height": float_prop(a, props::HEIGHT, 0.0),
                "viewModelId": a.reference(props::VIEW_MODEL_ID),
                "active": Some(a.id()) == active,
            })
        })
        .collect();

    let mut instances = Vec::new();
    for o in objs {
        if o.type_key != types::COMPONENT_INSTANCE {
            continue;
        }
        let overrides: Vec<Json> = objs
            .iter()
            .filter(|c| c.type_key == types::VIEW_MODEL_OVERRIDE && c.parent_id() == Some(o.id()))
            .map(|ov| {
                json!({
                    "id": ov.id(),
                    "vmPropertyId": ov.reference(props::VM_PROPERTY_ID),
                    "numberValue": ov.get(props::NUMBER_VALUE).and_then(|v| prop_def(props::NUMBER_VALUE).map(|d| serde_json::from_str::<Json>(&value_to_json(d, v)).unwrap_or(Json::Null))),
                    "boolDefault": ov.get(props::BOOL_DEFAULT).and_then(|v| match v { Value::Bool(b) => Some(Json::Bool(*b)), _ => None }),
                    "stringValue": ov.get(props::STRING_VALUE).and_then(|v| match v { Value::String(s) => Some(Json::String(s.clone())), _ => None }),
                    "colorDefault": ov.get(props::COLOR_DEFAULT).and_then(|v| prop_def(props::COLOR_DEFAULT).map(|d| serde_json::from_str::<Json>(&value_to_json(d, v)).unwrap_or(Json::Null))),
                })
            })
            .collect();
        instances.push(json!({
            "id": o.id(),
            "parentId": o.parent_id(),
            "name": str_prop(o, props::NAME),
            "artboardId": o.reference(props::ARTBOARD_ID),
            "stateMachineName": str_prop(o, props::STATE_MACHINE_NAME),
            "viewModelId": o.reference(props::VIEW_MODEL_ID),
            "x": float_prop(o, props::X, 0.0),
            "y": float_prop(o, props::Y, 0.0),
            "overrides": overrides,
        }));
    }
    json!({
        "artboards": artboards,
        "instances": instances,
    })
}

pub(crate) fn view_models(doc: &EditDocument) -> Json {
    let objs = &doc.document().objects;
    let vms: Vec<Json> = objs
        .iter()
        .filter(|o| o.type_key == types::VIEW_MODEL)
        .map(|vm| {
            let props_list: Vec<Json> = objs
                .iter()
                .filter(|c| c.type_key == types::VIEW_MODEL_PROPERTY && c.parent_id() == Some(vm.id()))
                .map(|p| {
                    let kind = match ViewModelKind::from_u32(p.uint(props::VM_KIND)) {
                        Some(ViewModelKind::Number) | None => "number",
                        Some(ViewModelKind::Boolean) => "boolean",
                        Some(ViewModelKind::String) => "string",
                        Some(ViewModelKind::Color) => "color",
                        Some(ViewModelKind::Trigger) => "trigger",
                        Some(ViewModelKind::EnumKind) => "enumKind",
                    };
                    json!({
                        "id": p.id(),
                        "name": str_prop(p, props::NAME),
                        "vmKind": kind,
                        "numberValue": float_prop(p, props::NUMBER_VALUE, 0.0),
                        "boolDefault": matches!(p.get(props::BOOL_DEFAULT), Some(Value::Bool(true))),
                        "stringValue": str_prop(p, props::STRING_VALUE),
                        "colorDefault": format!("#{:08X}", p.color(props::COLOR_DEFAULT)),
                        "enumValues": str_prop(p, props::ENUM_VALUES),
                    })
                })
                .collect();
            json!({
                "id": vm.id(),
                "name": str_prop(vm, props::NAME),
                "properties": props_list,
            })
        })
        .collect();

    let bindings: Vec<Json> = objs
        .iter()
        .filter(|o| o.type_key == types::PROPERTY_BINDING)
        .map(|b| {
            let dir = match BindingDir::from_u32(b.uint(props::BINDING_DIR)) {
                Some(BindingDir::VmToTarget) | None => "vmToTarget",
                Some(BindingDir::TargetToVm) => "targetToVm",
                Some(BindingDir::TwoWay) => "twoWay",
            };
            let parent_type = b
                .parent_id()
                .and_then(|pid| doc.get(pid))
                .and_then(|po| type_def(po.type_key))
                .map(|td| td.name)
                .unwrap_or("");
            json!({
                "id": b.id(),
                "parentId": b.parent_id(),
                "parentType": parent_type,
                "vmPropertyId": b.reference(props::VM_PROPERTY_ID),
                "targetProperty": str_prop(b, props::TARGET_PROPERTY),
                "bindingDir": dir,
            })
        })
        .collect();

    json!({
        "viewModels": vms,
        "bindings": bindings,
    })
}
