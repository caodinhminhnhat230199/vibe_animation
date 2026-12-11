//! A property value from JSON, checked against its registry definition.

use crate::EditError;
use vbie_format::{FormatError, Value, value_from_json};
use vbie_schema::{Kind, PropDef};

pub(crate) fn parse_value(
    def: &'static PropDef,
    json: &serde_json::Value,
) -> Result<Value, EditError> {
    match value_from_json(def, &json.to_string(), 0) {
        Ok(Some(v)) => Ok(v),
        Ok(None) => Err(EditError::UnknownProperty(
            json.as_str().unwrap_or_default().to_owned(),
        )),
        Err(FormatError::InvalidNumber { .. }) => Err(EditError::NonFinite { key: def.name }),
        Err(_) => Err(EditError::WrongKind {
            key: def.name,
            expected: expected(def),
        }),
    }
}

fn expected(def: &PropDef) -> &'static str {
    match def.kind {
        Kind::Float => "number",
        Kind::Uint if def.json_property_name => "property name",
        Kind::Uint => "integer",
        Kind::Id => "object id",
        Kind::Enum => "enum name",
        Kind::Color => "color",
        Kind::String => "string",
        Kind::Bytes => "base64 string",
        Kind::Bool => "boolean",
    }
}
