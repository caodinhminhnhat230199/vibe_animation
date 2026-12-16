use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

use serde_json::{Value, json};
use vbie_editor_core::{EditError, Editor};
use vbie_format::{MAX_BYTES, MAX_OBJECTS, Value as PropertyValue};

use crate::Failure;

#[derive(thiserror::Error, Debug)]
pub(super) enum FileError {
    #[error("expected a regular input file")]
    NotRegular,
    #[error("document exceeds the 16 MiB file limit")]
    TooLarge,
    #[error("file tool is unavailable")]
    Unavailable,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Edit(#[from] EditError),
}

pub(super) struct Files<'a> {
    input: Option<&'a str>,
    output: Option<&'a str>,
}

pub(super) fn bound_document(editor: &Editor) -> Result<(), FileError> {
    let objects = &editor.document().objects;
    if objects.len() > MAX_OBJECTS {
        return Err(FileError::TooLarge);
    }
    let mut remaining = MAX_BYTES;
    for property in objects.iter().flat_map(|object| &object.properties) {
        let size = match &property.value {
            PropertyValue::String(text) => text.len(),
            PropertyValue::Bytes(bytes) => bytes.len(),
            _ => 0,
        };
        remaining = remaining.checked_sub(size).ok_or(FileError::TooLarge)?;
    }
    Ok(())
}

impl<'a> Files<'a> {
    pub fn parse(args: &[&'a str]) -> Result<Self, Failure> {
        let mut files = Self {
            input: None,
            output: None,
        };
        let (pairs, rest) = args.as_chunks::<2>();
        for [flag, path] in pairs {
            match *flag {
                "--file" if files.input.is_none() => files.input = Some(path),
                "--save"
                    if files.output.is_none()
                        && (path.ends_with(".vbie") || path.ends_with(".vbie.json")) =>
                {
                    files.output = Some(path)
                }
                _ => return Err(Failure::Usage),
            }
        }
        if !rest.is_empty() {
            return Err(Failure::Usage);
        }
        Ok(files)
    }

    pub fn open(&self) -> Result<Option<Editor>, FileError> {
        let Some(path) = self.input else {
            return Ok(None);
        };
        let meta = fs::metadata(path)?;
        if !meta.is_file() {
            return Err(FileError::NotRegular);
        }
        if meta.len() > MAX_BYTES as u64 {
            return Err(FileError::TooLarge);
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_BYTES {
            return Err(FileError::TooLarge);
        }
        let editor = Editor::open(&bytes)?;
        bound_document(&editor)?;
        Ok(Some(editor))
    }

    pub fn has_tool(&self, name: &str) -> bool {
        (name == "open_document" && self.input.is_some())
            || (name == "save_document" && self.output.is_some())
    }

    pub fn tools(&self) -> impl Iterator<Item = Value> + '_ {
        [("open_document", "Discard session edits and reopen the configured input file"),
         ("save_document", "Save the current document to the configured output file")]
            .into_iter().filter(|(name, _)| self.has_tool(name)).map(|(name, description)| json!({
                "name":name,"description":description,"inputSchema":{"type":"object","properties":{},"additionalProperties":false}
            }))
    }

    pub fn call(&self, name: &str, editor: &mut Editor) -> Result<Value, FileError> {
        match name {
            "open_document" => {
                *editor = self.open()?.ok_or(FileError::Unavailable)?;
                Ok(json!({"opened":true}))
            }
            "save_document" => {
                let path = self.output.ok_or(FileError::Unavailable)?;
                let bytes = if path.ends_with(".json") {
                    editor.save_json().into_bytes()
                } else {
                    editor.export_binary()
                };
                if bytes.len() > MAX_BYTES {
                    return Err(FileError::TooLarge);
                }
                save(Path::new(path), &bytes)?;
                Ok(json!({"saved":true}))
            }
            _ => Err(FileError::Unavailable),
        }
    }
}

/// Write beside the destination, then replace it only after a successful write.
fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("missing output file name"))?;
    for counter in 0..32 {
        let mut temp_name = name.to_os_string();
        temp_name.push(format!(".{}.{}.tmp", std::process::id(), counter));
        let temp = path.with_file_name(temp_name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = match options.open(&temp) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let result = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        return result;
    }
    Err(io::Error::other(
        "could not reserve a temporary output file",
    ))
}
