//! `.vbie` format: v1 document model, binary and JSON readers/writers.

mod base64;
mod binary;
mod check;
mod color;
mod error;
mod json;
mod model;
mod varuint;

pub use binary::{read_binary, write_binary};
pub use check::{validate, validate_ref};
pub use color::parse_color;
pub use error::FormatError;
pub use json::{read_json, value_from_json, value_to_json, write_json};
pub use model::{Document, LoadReport, MAX_BYTES, MAX_OBJECTS, Object, Property, Value, Version};

/// Reads either encoding, detected from the first bytes.
pub fn from_bytes(bytes: &[u8]) -> Result<(Document, LoadReport), FormatError> {
    if bytes.len() > MAX_BYTES {
        return Err(FormatError::TooLarge { bytes: bytes.len() });
    }
    if bytes.starts_with(b"VBIE") {
        return read_binary(bytes);
    }
    match bytes.iter().find(|b| !b.is_ascii_whitespace()) {
        Some(b'{') => read_json(bytes),
        _ => Err(FormatError::WrongFormat),
    }
}
