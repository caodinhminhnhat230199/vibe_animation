use crate::document::Version;

/// Everything that can go wrong while reading or validating a `.vbie.json` file.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum FormatError {
    #[error("invalid JSON: {0}")]
    Json(String),
    #[error("not a vbie file (\"format\" must be \"vbie\")")]
    WrongFormat,
    #[error("unsupported version {}.{}", .0.major, .0.minor)]
    UnsupportedVersion(Version),
    #[error("object {id} has unsupported type {type_name:?}")]
    UnsupportedType { id: u32, type_name: String },
    #[error("duplicate object id {0}")]
    DuplicateId(u32),
    #[error("object {id} references missing object {parent_id}")]
    MissingParent { id: u32, parent_id: u32 },
    #[error("object {id} must reference a {expected}")]
    WrongParentType { id: u32, expected: &'static str },
    #[error("parent cycle through object {0}")]
    ParentCycle(u32),
    #[error("object {id} has a non-finite number in {field:?}")]
    InvalidNumber { id: u32, field: &'static str },
    #[error("invalid color {0:?}")]
    InvalidColor(String),
    #[error("input is too large ({bytes} bytes)")]
    TooLarge { bytes: usize },
    #[error("too many objects ({0})")]
    TooManyObjects(usize),
}
