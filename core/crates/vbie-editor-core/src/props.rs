//! Posed property values (`posed_json`) and the `props` query: each property the objects
//! share, its value and whether it is keyed.

use crate::query::{to_json, value_json};
use crate::resolve::existing;
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use std::collections::HashSet;
use vbie_format::{Object, Value};
use vbie_runtime::Instance;
use vbie_runtime::animation::KeyValue;
use vbie_schema::{PROPS, PropDef, prop_def, props, types};

/// `o`'s value for `key` at the pose of `inst` when the model reads it (an animatable
/// float or color), else `value_json`.
pub(crate) fn posed_json(o: &Object, key: u16, inst: Option<&Instance>) -> Json {
    let posed = match inst.and_then(|i| i.value(o.id(), key)) {
        Some(KeyValue::Float(v)) => Value::Float(v),
        Some(KeyValue::Color(c)) => Value::Color(c),
        None => return value_json(o, key),
    };
    prop_def(key).map_or(Json::Null, |def| to_json(def, &posed))
}

/// `PropsInfo`. With `animation`, animatable values are posed (`inst`) and `animated`
/// means keyed in that animation; without, keyed in any animation.
pub(crate) fn props_of(
    doc: &EditDocument,
    ids: &[u32],
    animation: Option<u32>,
    inst: Option<&Instance>,
) -> Result<Json, EditError> {
    let objs: Vec<&Object> = ids
        .iter()
        .map(|&id| existing(doc, id))
        .collect::<Result<_, _>>()?;
    let keyed: HashSet<(u32, u32)> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::KEYED_PROPERTY)
        .filter(|o| animation.is_none_or(|a| o.parent_id() == Some(a)))
        .filter_map(|o| match o.get(props::PROPERTY) {
            Some(Value::Uint(p)) => Some((o.reference(props::OBJECT_ID)?, *p)),
            _ => None,
        })
        .collect();
    let mut out = Map::new();
    let Some(first) = objs.first() else {
        return Ok(Json::Object(out));
    };
    let owned = |d: &&PropDef| objs.iter().all(|o| d.owned_by(o.type_key));
    for def in PROPS.iter().filter(owned) {
        if def.key == props::ID || def.key == props::PARENT_ID {
            continue;
        }
        let value = posed_json(first, def.key, inst);
        let mixed = objs.iter().any(|o| posed_json(o, def.key, inst) != value);
        let value = if mixed { Json::Null } else { value };
        let key = u32::from(def.key);
        let animated = objs.iter().any(|o| keyed.contains(&(o.id(), key)));
        out.insert(
            def.name.to_owned(),
            json!({"value": value, "mixed": mixed, "animated": animated}),
        );
    }
    Ok(Json::Object(out))
}
