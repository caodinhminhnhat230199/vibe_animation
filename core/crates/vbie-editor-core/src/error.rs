use vbie_format::FormatError;

/// Everything an editor command or query can fail with. `code()` is the stable id the UI matches on.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EditError {
    #[error("bad command: {0}")]
    BadCommand(String),
    #[error("bad query: {0}")]
    BadQuery(String),
    #[error("unknown object {0}")]
    UnknownId(u32),
    #[error("unknown type {0:?}")]
    UnknownType(String),
    #[error("unknown property {0:?}")]
    UnknownProperty(String),
    #[error("{type_name} has no property {key:?}")]
    NotOwned {
        type_name: &'static str,
        key: &'static str,
    },
    #[error("property {key:?} expects a {expected} value")]
    WrongKind {
        key: &'static str,
        expected: &'static str,
    },
    #[error("property {key:?} must be a finite number")]
    NonFinite { key: &'static str },
    #[error("{type_name} must be a child of {expected}")]
    WrongParent {
        type_name: &'static str,
        expected: &'static str,
    },
    #[error("{0} takes no parent")]
    NoParentAllowed(&'static str),
    #[error("object id {0} already exists")]
    DuplicateId(u32),
    #[error("property {0:?} cannot be set directly")]
    ReadOnlyKey(&'static str),
    #[error("property {0:?} is required")]
    RequiredKey(&'static str),
    #[error("object {id} cannot move into its own subtree")]
    Cycle { id: u32 },
    #[error("object {0} has no transform")]
    NotTransformable(u32),
    #[error("object {0} is not a Shape")]
    NotShape(u32),
    #[error("object {0} is not an animation of the active artboard")]
    NotAnimation(u32),
    #[error("{type_name} property {key:?} cannot be animated")]
    NotAnimatable {
        type_name: &'static str,
        key: &'static str,
    },
    #[error("object {0} is not a keyframe")]
    NotKeyframe(u32),
    #[error("object {0} is not a state machine")]
    NotStateMachine(u32),
    #[error("no preview is running")]
    NotPlaying,
    #[error("cannot read SVG: {0}")]
    BadSvg(String),
    #[error("cannot import the PSD: {0}")]
    BadPsd(String),
    #[error("cannot read Figma JSON: {0}")]
    BadFigma(String),
    #[error("cannot render: {0}")]
    Render(String),
    #[error("the document has no artboard")]
    NoArtboard,
    #[error("a transaction is already open")]
    TransactionOpen,
    #[error("no transaction is open")]
    NoTransaction,
    #[error("invalid document: {0}")]
    Invalid(FormatError),
    #[error("cannot open file: {0}")]
    BadFile(FormatError),
    #[error("editor block must be a JSON object")]
    BadEditorBlock,
    #[error("op #{op_index} ({op}): {detail}")]
    BatchFailed {
        op_index: usize,
        op: String,
        code: &'static str,
        detail: String,
    },
}

impl EditError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadCommand(_) => "badCommand",
            Self::BadQuery(_) => "badQuery",
            Self::UnknownId(_) => "unknownId",
            Self::UnknownType(_) => "unknownType",
            Self::UnknownProperty(_) => "unknownProperty",
            Self::NotOwned { .. } => "notOwned",
            Self::WrongKind { .. } => "wrongKind",
            Self::NonFinite { .. } => "nonFinite",
            Self::WrongParent { .. } => "wrongParent",
            Self::NoParentAllowed(_) => "noParentAllowed",
            Self::DuplicateId(_) => "duplicateId",
            Self::ReadOnlyKey(_) => "readOnlyKey",
            Self::RequiredKey(_) => "requiredKey",
            Self::Cycle { .. } => "cycle",
            Self::NotTransformable(_) => "notTransformable",
            Self::NotShape(_) => "notShape",
            Self::NotAnimation(_) => "notAnimation",
            Self::NotAnimatable { .. } => "notAnimatable",
            Self::NotKeyframe(_) => "notKeyframe",
            Self::NotStateMachine(_) => "notStateMachine",
            Self::NotPlaying => "notPlaying",
            Self::BadSvg(_) => "badSvg",
            Self::BadFigma(_) => "badFigma",
            Self::BadPsd(_) => "badPsd",
            Self::Render(_) => "render",
            Self::NoArtboard => "noArtboard",
            Self::TransactionOpen => "transactionOpen",
            Self::NoTransaction => "noTransaction",
            Self::Invalid(_) => "invalid",
            Self::BadFile(_) => "badFile",
            Self::BadEditorBlock => "badEditorBlock",
            Self::BatchFailed { code, .. } => code,
        }
    }
}
