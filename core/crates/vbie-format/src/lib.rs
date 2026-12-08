//! `.vbie` format: v1 document model, binary reader/writer, and the P0 JSON parser.

mod base64;
mod binary;
mod check;
mod color;
mod error;
mod json;
mod model;
pub mod p0;
mod varuint;

pub use binary::{read_binary, write_binary};
pub use color::parse_color;
pub use error::FormatError;
pub use json::{read_json, write_json};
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
