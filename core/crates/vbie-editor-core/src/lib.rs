//! Editor core: the edit document and its validated commands.

// ponytail: the Editor (Task 4) is the first non-test caller of `resolve` and `edit`; drop these allows then.
#[allow(dead_code)]
mod command;
mod doc;
#[allow(dead_code)]
mod edit;
mod error;

pub use command::{Command, Key, NewObject, parse_commands};
pub use doc::EditDocument;
pub use error::EditError;

// Declared layer dependencies that later tasks use.
use vbie_draw as _;
use vbie_runtime as _;
