//! Editor core: the edit document, its validated commands, transactions and history.

mod command;
mod doc;
mod edit;
mod editor;
mod error;
mod history;

pub use command::{Command, Key, NewObject, parse_commands};
pub use doc::EditDocument;
pub use editor::Editor;
pub use error::EditError;

// Declared layer dependencies that later tasks use.
use vbie_draw as _;
use vbie_runtime as _;
