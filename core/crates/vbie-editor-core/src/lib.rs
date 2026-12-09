//! Editor core: the edit document, its validated commands, transactions, history,
//! preview draw list and queries.

mod command;
mod doc;
mod edit;
mod editor;
mod error;
mod geom;
mod history;
mod io;
mod preview;
mod query;
mod transform;

pub use command::{Command, Key, NewObject, parse_commands};
pub use doc::EditDocument;
pub use editor::Editor;
pub use error::EditError;
pub use query::{Query, parse_query};
