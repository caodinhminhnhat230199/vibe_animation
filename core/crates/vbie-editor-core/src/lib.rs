//! Editor core: the edit document and its validated commands.

// ponytail: the edit engine (next task) consumes the crate-private parts; drop the dead_code allows then.
#[allow(dead_code)]
mod command;
#[allow(dead_code)]
mod doc;
mod error;

pub use command::{Command, Key, NewObject, parse_commands};
pub use doc::EditDocument;
pub use error::EditError;

// Declared layer dependencies that later tasks use.
use vbie_draw as _;
use vbie_runtime as _;
