//! `.vbie` format: v1 document model, binary reader/writer, and the P0 JSON parser.

mod binary;
mod color;
mod error;
mod model;
pub mod p0;
mod varuint;

pub use binary::{read_binary, write_binary};
pub use color::parse_color;
pub use error::FormatError;
pub use model::{Document, LoadReport, MAX_BYTES, MAX_OBJECTS, Object, Property, Value, Version};
