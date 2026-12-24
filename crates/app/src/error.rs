//! The one error of the application layer. This module says which category, and so which
//! exit code, each library error belongs to. A use case classifies a failure
//! itself only where its context changes the meaning (`init`).

use std::path::{Path, PathBuf};

use rulelink_adapter_remote::RemoteError;
use rulelink_adapter_scan_fs::{Error as ScanError, TargetError};
use rulelink_adapter_sdk::{
    ConfigError as SettingsError, QuestionId, RecipeError, StorageError, StorageErrorKind,
    UndeclaredProperty,
};
use rulelink_config::Error as LoadError;
use rulelink_model::{
    AddError, BlankRuleId, BlankSearchText, DraftError, EditError, InvalidIdPrefix, LifecycleError,
    RuleId, SharedIdentifier,
};

/// Application-level failure. The variant is the category; `Input`, `Config` and `Source`
/// keep the typed cause. Read the cause by matching the variants: for these three the message
/// already holds it, so `source()` does not repeat it.
///
/// ```
/// use rulelink_app::{Error, InputError, RuleId};
///
/// let err = Error::from(InputError::UnknownRule(RuleId("RULE-999".to_owned())));
/// assert_eq!(err.exit_code(), 2);
/// assert_eq!(
///     err.to_string(),
///     "invalid input: RULE-999 is not a Rule of this project"
/// );
/// assert!(matches!(err, Error::Input(InputError::UnknownRule(_))));
/// ```
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Invalid input: a value the user supplied is refused.
    #[error("invalid input: {0}")]
    Input(InputError),
    /// Invalid configuration.
    #[error("configuration error: {0}")]
    Config(ConfigError),
    /// Source unreadable, invalid or not found.
    #[error("source error: {0}")]
    Source(SourceError),
    /// An outside service a Recipe reads failed or refused the credentials.
    #[error("remote service error: {0}")]
    Remote(String),
    /// The person stopped the run (Ctrl-C, or no Answer to a Question).
    #[error("interrupted: {0}")]
    Interrupted(String),
    /// Unexpected internal error.
    #[error("internal error: {0}")]
    Internal(String),
}

impl Error {
    /// Exit code of the error (docs/architecture/00, section 9.2).
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Input(_) | Self::Config(_) => 2,
            Self::Source(_) => 3,
            Self::Remote(_) => 4,
            Self::Internal(_) => 10,
            Self::Interrupted(_) => 130,
        }
    }

    /// A refused transition. One caused by the rules file also names it.
    pub(crate) fn transition(cause: LifecycleError, rules_file: Result<&Path, Self>) -> Self {
        use LifecycleError as E;
        match cause {
            // A Rule or replacement the user named, or a transition they asked for.
            E::RuleNotFound(_)
            | E::TransitionRefused { .. }
            | E::ReplacementNotFound(_)
            | E::SelfReplacement(_) => InputError::Lifecycle(cause).into(),
            // The rules file contradicts itself.
            E::SharedIdentifier { .. } => match rules_file {
                Ok(path) => SourceError::Transition {
                    cause,
                    rules_file: path.to_path_buf(),
                }
                .into(),
                Err(missing) => missing,
            },
        }
    }

    /// A refused edit of a Rule.
    pub(crate) fn edit(cause: EditError, rules_file: Result<&Path, Self>) -> Self {
        match cause {
            EditError::Refused(refusal) => Self::transition(refusal, rules_file),
            EditError::UnknownRelated(_) | EditError::SelfRelated(_) => {
                InputError::Edit(cause).into()
            }
        }
    }

    /// Several Rules of the rules file have an Identifier that had to name one.
    pub(crate) fn shared_identifier(
        cause: SharedIdentifier,
        rules_file: Result<&Path, Self>,
    ) -> Self {
        match rules_file {
            Ok(path) => SourceError::SharedIdentifier {
                cause,
                rules_file: path.to_path_buf(),
            }
            .into(),
            Err(missing) => missing,
        }
    }
}

/// Why a value the user supplied is refused.
///
/// The variant follows the operation, so one mistake has several shapes: an unknown Rule is
/// [`UnknownRule`](Self::UnknownRule) for `explain` and `where`, and
/// [`LifecycleError::RuleNotFound`] for a transition or an edit, and
/// [`LifecycleError::ReplacementNotFound`] as the replacement given to `obsolete`; an unknown
/// related Rule is
/// [`Add`](Self::Add) or [`Edit`](Self::Edit).
#[derive(Debug, thiserror::Error)]
pub enum InputError {
    /// A value of a new or edited Rule.
    #[error(transparent)]
    Draft(DraftError),
    /// A search text.
    #[error(transparent)]
    BlankSearchText(BlankSearchText),
    /// A blank Identifier.
    #[error(transparent)]
    BlankRuleId(BlankRuleId),
    /// A Rule that cannot be added.
    #[error(transparent)]
    Add(AddError),
    /// A transition the Rules do not allow.
    #[error(transparent)]
    Lifecycle(LifecycleError),
    /// A change to a Rule.
    #[error(transparent)]
    Edit(EditError),
    /// The Storage refuses what it was given.
    #[error(transparent)]
    Storage(StorageError),
    /// A path that cannot be scanned.
    #[error(transparent)]
    Target(TargetError),
    /// An Identifier the Source does not know.
    #[error("{0} is not a Rule of this project")]
    UnknownRule(RuleId),
    /// A Recipe identifier no Recipe has.
    #[error("no Recipe is named `{id}`; the Recipes are: {}", .known.join(", "))]
    UnknownRecipe {
        /// The identifier, as typed.
        id: String,
        /// The identifiers of the Recipes.
        known: Vec<&'static str>,
    },
    /// An `--answer` that is not `<id>=<value>`.
    #[error("--answer `{0}` must be written <id>=<value>, with a non-empty <id>")]
    MalformedAnswer(String),
    /// The Recipe refused an Answer given with `--answer`.
    #[error("--answer {question}: {reason}")]
    RefusedAnswer {
        /// The Question.
        question: QuestionId,
        /// Why the Recipe refused it.
        reason: String,
    },
    /// What a Recipe was given, or what it names, is refused.
    #[error(transparent)]
    Recipe(Box<dyn std::error::Error + Send + Sync>),
}

/// Why the configuration is refused.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// `rulelink.toml` is missing, unreadable or invalid.
    #[error(transparent)]
    Load(LoadError),
    /// The Identifier prefix given to `init`.
    #[error(transparent)]
    Prefix(InvalidIdPrefix),
    /// `init` found a setup and changed nothing.
    #[error("already initialised: {name} exists, nothing was changed")]
    AlreadyInitialised {
        /// The file that exists.
        name: &'static str,
    },
    /// The Storage to create already exists.
    #[error(transparent)]
    Storage(StorageError),
    /// The exclusion patterns of `scan.exclude`.
    #[error(transparent)]
    Exclude(ScanError),
    /// The settings of a Recipe, in `[recipe.<id>]`.
    #[error("[recipe.{id}]: {cause}")]
    Recipe {
        /// The Recipe.
        id: &'static str,
        /// Every problem found.
        cause: SettingsError,
    },
    /// The command works on a rules file, and the Rules are on a Remote.
    #[error("this command works on a rules file, and with `[remote]` the Remote holds the Rules")]
    NoRulesFile,
    /// The command signs in to a Remote, and the project has none.
    #[error("`rulelink.toml` has no `[remote]` section: add one to sign in to a Remote")]
    NoRemote,
    /// A program that nobody asked to use this Remote found it in `rulelink.toml`.
    #[error(
        "the Rules are on the Remote {url}, which was not used from this machine yet: if you trust it, run `rulelink login` or `rulelink doctor` in the project, then try again"
    )]
    UnknownRemote {
        /// The Remote.
        url: String,
    },
    /// An environment variable that chooses how the Remote is used holds an unknown value, or
    /// a token is set for another Remote.
    #[error(transparent)]
    Environment(RemoteError),
}

/// Why the Source cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    /// The Storage cannot be read or written, or its content is broken.
    #[error(transparent)]
    Storage(StorageError),
    /// The Source holds the highest Identifier number.
    #[error(transparent)]
    IdentifiersExhausted(AddError),
    /// Several Rules have an Identifier that had to name one, when reading it. A transition
    /// or an edit refused for this reason is [`Transition`](Self::Transition).
    #[error("{cause} (rules file: {})", .rules_file.display())]
    SharedIdentifier {
        /// The Identifier.
        cause: SharedIdentifier,
        /// The rules file, as `rulelink.toml` names it.
        rules_file: PathBuf,
    },
    /// A transition the rules file makes impossible.
    #[error("{cause} (rules file: {})", .rules_file.display())]
    Transition {
        /// The refusal.
        cause: LifecycleError,
        /// The rules file, as `rulelink.toml` names it.
        rules_file: PathBuf,
    },
}

impl From<InputError> for Error {
    fn from(err: InputError) -> Self {
        Self::Input(err)
    }
}

impl From<ConfigError> for Error {
    fn from(err: ConfigError) -> Self {
        Self::Config(err)
    }
}

impl From<SourceError> for Error {
    fn from(err: SourceError) -> Self {
        Self::Source(err)
    }
}

impl From<DraftError> for Error {
    fn from(err: DraftError) -> Self {
        InputError::Draft(err).into()
    }
}

impl From<BlankSearchText> for Error {
    fn from(err: BlankSearchText) -> Self {
        InputError::BlankSearchText(err).into()
    }
}

impl From<BlankRuleId> for Error {
    fn from(err: BlankRuleId) -> Self {
        InputError::BlankRuleId(err).into()
    }
}

impl From<AddError> for Error {
    fn from(err: AddError) -> Self {
        match err {
            AddError::UnknownRelated(_) => InputError::Add(err).into(),
            // The Source holds the highest number: it is the Source that is full.
            AddError::IdentifierSpaceExhausted(_) => SourceError::IdentifiersExhausted(err).into(),
        }
    }
}

impl From<LoadError> for Error {
    fn from(err: LoadError) -> Self {
        // Exhaustive, so that a new cause has to be classified.
        match err {
            LoadError::NotFound(_) | LoadError::Unreadable { .. } | LoadError::Invalid(_) => {
                ConfigError::Load(err).into()
            }
        }
    }
}

impl From<InvalidIdPrefix> for Error {
    fn from(err: InvalidIdPrefix) -> Self {
        ConfigError::Prefix(err).into()
    }
}

/// Never the user's mistake: a setting was read that no parser was told about.
impl From<UndeclaredProperty> for Error {
    fn from(err: UndeclaredProperty) -> Self {
        Self::Internal(err.to_string())
    }
}

/// The same for every Storage adapter.
impl From<StorageError> for Error {
    fn from(err: StorageError) -> Self {
        use StorageErrorKind as Kind;
        match err.kind() {
            Kind::NotFound
            | Kind::Invalid
            | Kind::WrongShape { .. }
            | Kind::ReadFailed
            | Kind::WriteFailed => SourceError::Storage(err).into(),
            Kind::AlreadyExists => ConfigError::Storage(err).into(),
            Kind::Refused => InputError::Storage(err).into(),
        }
    }
}

/// A failure of the Remote; an unknown `RULELINK_SESSION_STORE` is a configuration mistake,
/// and a session that cannot be kept is the machine's.
impl From<RemoteError> for Error {
    fn from(err: RemoteError) -> Self {
        match err {
            RemoteError::SessionStore { .. } | RemoteError::TokenScope { .. } => {
                ConfigError::Environment(err).into()
            }
            RemoteError::Session { .. } => Self::Internal(err.to_string()),
            RemoteError::Unreachable { .. }
            | RemoteError::NoState { .. }
            | RemoteError::Unauthenticated { .. }
            | RemoteError::NotImplemented { .. }
            | RemoteError::Refused { .. }
            | RemoteError::Unsupported { .. }
            | RemoteError::Login { .. } => Self::Remote(err.to_string()),
        }
    }
}

/// Each cause of a Recipe failure has its own category.
impl From<RecipeError> for Error {
    fn from(err: RecipeError) -> Self {
        match err {
            RecipeError::Input(cause) => InputError::Recipe(cause).into(),
            RecipeError::Storage(cause) => cause.into(),
            RecipeError::IdentifiersExhausted(cause) => cause.into(),
            RecipeError::Service(message) => Self::Remote(message),
            RecipeError::Internal(message) => Self::Internal(message),
        }
    }
}

impl From<ScanError> for Error {
    fn from(err: ScanError) -> Self {
        match err {
            ScanError::InvalidExclude { .. } => ConfigError::Exclude(err).into(),
            ScanError::Unreadable { .. } => Self::Internal(err.to_string()),
        }
    }
}

impl From<TargetError> for Error {
    fn from(err: TargetError) -> Self {
        use TargetError as E;
        match err {
            // A path the user typed.
            E::NotFound(_) | E::Outside(_) | E::NotAFile(_) | E::Invalid { .. } => {
                InputError::Target(err).into()
            }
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

#[cfg(test)]
mod tests {
    use rulelink_adapter_sdk::CancellationToken;
    use rulelink_config::{CONFIG_FILE, DEFAULT_SOURCE_PATH};

    use super::*;
    use crate::Workspace;

    async fn initialised() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        crate::init::init(dir.path(), "RULE", &CancellationToken::default())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        dir
    }

    async fn refused_approval(root: &Path) -> Error {
        let project = Workspace::open(root, &CancellationToken::default())
            .await
            .unwrap_or_else(|e| panic!("{e}"))
            .value;
        match crate::rules::approve(&project, &RuleId("RULE-001".to_owned())).await {
            Err(err) => err,
            Ok(()) => panic!("approve was accepted"),
        }
    }

    #[tokio::test]
    async fn a_refused_value_keeps_its_cause() {
        let dir = initialised().await;
        let err = refused_approval(dir.path()).await;
        assert!(
            matches!(
                &err,
                Error::Input(InputError::Lifecycle(LifecycleError::RuleNotFound(id)))
                    if id.0 == "RULE-001"
            ),
            "{err:?}"
        );
        assert_eq!(err.exit_code(), 2);
    }

    #[tokio::test]
    async fn a_refused_configuration_keeps_its_cause() {
        let dir = initialised().await;
        let again = crate::init::init(dir.path(), "RULE", &CancellationToken::default()).await;
        assert!(
            matches!(
                again,
                Err(Error::Config(ConfigError::AlreadyInitialised {
                    name: CONFIG_FILE
                }))
            ),
            "{again:?}"
        );

        std::fs::remove_file(dir.path().join(CONFIG_FILE)).unwrap_or_else(|e| panic!("{e}"));
        let opened = Workspace::open(dir.path(), &CancellationToken::default()).await;
        assert!(
            matches!(
                opened,
                Err(Error::Config(ConfigError::Load(LoadError::NotFound(_))))
            ),
            "{opened:?}"
        );
    }

    #[tokio::test]
    async fn a_broken_source_keeps_its_cause_and_names_the_rules_file() {
        let dir = initialised().await;
        let source = dir.path().join(DEFAULT_SOURCE_PATH);
        let rule = r#"{"id":"RULE-001","title":"T","statement":"S","status":"proposed"}"#;
        std::fs::write(
            &source,
            format!(r#"{{"format":1,"rules":[{rule},{rule}]}}"#),
        )
        .unwrap_or_else(|e| panic!("{e}"));

        let err = refused_approval(dir.path()).await;
        assert!(
            matches!(
                &err,
                Error::Source(SourceError::Transition {
                    cause: LifecycleError::SharedIdentifier { .. },
                    rules_file,
                }) if rules_file == Path::new(DEFAULT_SOURCE_PATH)
            ),
            "{err:?}"
        );
        let named = format!("(rules file: {DEFAULT_SOURCE_PATH})");
        assert!(err.to_string().ends_with(&named), "{err}");

        std::fs::remove_file(&source).unwrap_or_else(|e| panic!("{e}"));
        let err = refused_approval(dir.path()).await;
        assert!(
            matches!(
                &err,
                Error::Source(SourceError::Storage(cause))
                    if *cause.kind() == StorageErrorKind::NotFound
            ),
            "{err:?}"
        );
        assert_eq!(err.exit_code(), 3);
    }
}
