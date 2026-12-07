//! Parser and validator for the P0 `.vbie.json` animation format.

mod color;
mod document;
mod error;
mod object;
mod validate;

pub use color::parse_color;
pub use document::{Document, SUPPORTED, Version, parse_json};
pub use error::FormatError;
pub use object::*;
