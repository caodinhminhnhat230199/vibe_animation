//! Saving and exporting, and the root `"editor"` block kept beside the document (Call 19).

use crate::{EditError, Editor};
use serde::Deserialize;
use serde_json::Value as Json;
use vbie_format::{write_binary, write_json};

impl Editor {
    /// Canonical `.vbie.json` text; with a block, `"editor": <compact JSON>` goes before
    /// the final `}`.
    pub fn save_json(&self) -> String {
        let text = write_json(self.document());
        match (&self.block, text.strip_suffix("\n}\n")) {
            (Some(block), Some(head)) => format!("{head},\n  \"editor\": {block}\n}}\n"),
            _ => text,
        }
    }

    /// Binary `.vbie`; the editor block is dropped.
    pub fn export_binary(&self) -> Vec<u8> {
        write_binary(self.document())
    }

    pub fn editor_block(&self) -> Option<&Json> {
        self.block.as_ref()
    }

    pub fn set_editor_block(&mut self, block: Json) -> Result<(), EditError> {
        if !block.is_object() {
            return Err(EditError::BadEditorBlock);
        }
        self.block = Some(block);
        Ok(())
    }
}

/// The root `"editor"` value of a JSON file, kept only when it is an object.
pub(crate) fn read_block(bytes: &[u8]) -> Option<Json> {
    #[derive(Deserialize)]
    struct Root {
        #[serde(default)]
        editor: Option<Json>,
    }
    let root: Root = serde_json::from_slice(bytes).ok()?;
    root.editor.filter(Json::is_object)
}
