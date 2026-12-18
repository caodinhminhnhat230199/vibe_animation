//! Immutable scene description built once by `File`; values are slot indices
//! into the artboard's `Slots`.

pub(crate) mod artboard;
pub(crate) mod constraints;
pub(crate) mod layout;
pub(crate) mod paint;
pub(crate) mod path;
pub(crate) mod scene;
pub(crate) mod state_machine;
pub(crate) mod viewmodel;
