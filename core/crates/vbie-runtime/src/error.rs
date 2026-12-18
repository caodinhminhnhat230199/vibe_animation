use vbie_format::FormatError;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RuntimeError {
    #[error(transparent)]
    Format(#[from] FormatError),
    #[error("artboard {0:?} not found")]
    ArtboardNotFound(String),
    #[error("state machine {0:?} not found")]
    StateMachineNotFound(String),
    #[error("file has no artboard")]
    NoArtboard,
    #[error("{0} is not supported")]
    NotSupported(&'static str),
    #[error("cyclic component reference")]
    ComponentCycle,
    #[error("component budget exceeded")]
    ComponentBudget,
}
