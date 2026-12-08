//! P0 `.vbie.json` parser (v0.1 schema), kept until the runtime moves to the v1 model.

mod document;
mod object;
mod validate;

pub use document::{Document, SUPPORTED, parse_json};
pub use object::*;
