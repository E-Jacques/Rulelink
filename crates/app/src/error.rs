/// Application-level failure.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Invalid input: a value the user supplied is refused.
    #[error("invalid input: {0}")]
    Input(String),
    /// The proposals file named for `import file` is refused; the cause stays typed.
    #[error("invalid input: {0}")]
    Import(#[from] crate::import::ImportError),
    /// Invalid configuration.
    #[error("configuration error: {0}")]
    Config(String),
    /// Source unreadable, invalid or not found.
    #[error("source error: {0}")]
    Source(String),
    /// Unexpected internal error.
    #[error("internal error: {0}")]
    Internal(String),
}

impl Error {
    /// Exit code of the error (docs/architecture/00, section 9.2).
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Input(_) | Self::Import(_) | Self::Config(_) => 2,
            Self::Source(_) => 3,
            Self::Internal(_) => 10,
        }
    }
}

/// Every variant is a refused user value.
impl From<rulelink_model::DraftError> for Error {
    fn from(err: rulelink_model::DraftError) -> Self {
        Self::Input(err.to_string())
    }
}

/// The only cause is a search text the user typed.
impl From<rulelink_model::BlankSearchText> for Error {
    fn from(err: rulelink_model::BlankSearchText) -> Self {
        Self::Input(err.to_string())
    }
}

impl From<rulelink_model::AddError> for Error {
    fn from(err: rulelink_model::AddError) -> Self {
        use rulelink_model::AddError as E;
        match err {
            E::UnknownRelated(_) => Self::Input(err.to_string()),
            // The Source holds the highest number: it is the Source that is full.
            E::IdentifierSpaceExhausted(_) => Self::Source(err.to_string()),
        }
    }
}

impl From<rulelink_model::BlankRuleId> for Error {
    fn from(err: rulelink_model::BlankRuleId) -> Self {
        Self::Input(err.to_string())
    }
}

impl From<rulelink_model::LifecycleError> for Error {
    fn from(err: rulelink_model::LifecycleError) -> Self {
        use rulelink_model::LifecycleError as E;
        match err {
            // A Rule or replacement the user named, or a transition they asked for.
            E::RuleNotFound(_)
            | E::TransitionRefused { .. }
            | E::ReplacementNotFound(_)
            | E::SelfReplacement(_) => Self::Input(err.to_string()),
            // The rules file contradicts itself.
            E::SharedIdentifier { .. } | E::ListedAsRetired(_) => Self::Source(err.to_string()),
        }
    }
}

impl From<rulelink_config::Error> for Error {
    fn from(err: rulelink_config::Error) -> Self {
        use rulelink_config::Error as E;
        match err {
            E::NotFound(_) | E::Unreadable { .. } | E::Invalid(_) => Self::Config(err.to_string()),
        }
    }
}

/// Never the user's mistake: a setting was read that no parser was told about.
impl From<rulelink_adapter_sdk::UndeclaredProperty> for Error {
    fn from(err: rulelink_adapter_sdk::UndeclaredProperty) -> Self {
        Self::Internal(err.to_string())
    }
}

/// The same for every Storage adapter.
impl From<rulelink_adapter_sdk::StorageError> for Error {
    fn from(err: rulelink_adapter_sdk::StorageError) -> Self {
        use rulelink_adapter_sdk::StorageErrorKind as Kind;
        let message = err.to_string();
        match err.kind() {
            Kind::NotFound
            | Kind::Invalid
            | Kind::WrongShape { .. }
            | Kind::ReadFailed
            | Kind::WriteFailed => Self::Source(message),
            Kind::AlreadyExists => Self::Config(message),
            Kind::Refused => Self::Input(message),
        }
    }
}

impl From<rulelink_adapter_scan_fs::Error> for Error {
    fn from(err: rulelink_adapter_scan_fs::Error) -> Self {
        use rulelink_adapter_scan_fs::Error as E;
        match err {
            E::InvalidExclude { .. } => Self::Config(err.to_string()),
            E::Unreadable { .. } => Self::Internal(err.to_string()),
        }
    }
}

impl From<rulelink_model::Error> for Error {
    fn from(err: rulelink_model::Error) -> Self {
        use rulelink_model::Error as E;
        match err {
            E::NotImplemented(_) => Self::Internal(err.to_string()),
        }
    }
}

impl From<rulelink_adapter_scan_fs::TargetError> for Error {
    fn from(err: rulelink_adapter_scan_fs::TargetError) -> Self {
        use rulelink_adapter_scan_fs::TargetError as E;
        match err {
            // A path the user typed.
            E::NotFound(_) | E::Outside(_) | E::NotAFile(_) | E::Invalid { .. } => {
                Self::Input(err.to_string())
            }
            E::Unreadable { .. } => Self::Internal(err.to_string()),
        }
    }
}
