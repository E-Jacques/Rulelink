//! The contract of a Storage adapter: split by what it can do, with one error for all of them.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use rulelink_model::{Rule, RuleId, RuleSet};

use crate::{ConfigResult, RawTable};

/// Cooperative cancellation flag shared between a process and what it runs.
///
/// ```
/// use rulelink_adapter_sdk::CancellationToken;
///
/// let token = CancellationToken::default();
/// token.clone().cancel();
/// assert!(token.is_cancelled());
/// ```
#[derive(Debug, Clone, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    /// Requests cancellation.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Whether cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// What the application gives an adapter when it creates it. The adapter keeps what it needs.
///
/// ```
/// use rulelink_adapter_sdk::AdapterContext;
///
/// let context = AdapterContext {
///     project_root: ".".into(),
///     cancel: Default::default(),
/// };
/// assert!(!context.cancel.is_cancelled());
/// ```
#[derive(Debug, Clone)]
pub struct AdapterContext {
    /// The directory that holds `rulelink.toml`.
    pub project_root: PathBuf,
    /// The cancellation signal of the process.
    pub cancel: CancellationToken,
}

/// What a caller may handle differently about a storage failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageErrorKind {
    /// The storage does not exist.
    NotFound,
    /// The storage to create already exists.
    AlreadyExists,
    /// The stored content is broken or of an unsupported format.
    Invalid,
    /// The stored content can be parsed but does not have the shape of a Rule set. A caller
    /// such as `check` reports it instead of failing.
    WrongShape {
        /// What does not fit, without naming the storage.
        detail: String,
        /// The line at fault, from 1, when it is known.
        line: Option<u32>,
    },
    /// The storage cannot be read.
    ReadFailed,
    /// The storage cannot be written.
    WriteFailed,
    /// The change is refused, although the storage works.
    Refused,
}

/// A storage failure, the same whichever adapter reports it.
///
/// ```
/// use rulelink_adapter_sdk::{StorageError, StorageErrorKind};
///
/// let error = StorageError::new(StorageErrorKind::NotFound, "rules.json", "rules.json not found");
/// assert_eq!(error.kind(), &StorageErrorKind::NotFound);
/// assert_eq!(error.to_string(), "rules.json not found");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct StorageError {
    kind: StorageErrorKind,
    location: String,
    message: String,
}

impl StorageError {
    /// A failure of the storage at `location`. `message` is a whole sentence for the user: it
    /// names the storage and gives the details.
    #[must_use]
    pub fn new(
        kind: StorageErrorKind,
        location: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            location: location.into(),
            message: message.into(),
        }
    }

    /// The category of the failure.
    #[must_use]
    pub fn kind(&self) -> &StorageErrorKind {
        &self.kind
    }

    /// Where the storage is, as text for display only: not always a path.
    #[must_use]
    pub fn location(&self) -> &str {
        &self.location
    }
}

/// Whether a write changed the storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    /// The storage was written.
    Changed,
    /// There was nothing to change: the storage was not touched.
    Unchanged,
}

/// A Rule set as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRuleSet {
    /// Its content.
    pub rules: RuleSet,
    /// Whether it is stored exactly as this adapter would write it.
    pub canonical: bool,
}

/// What every Storage adapter has: it is built from its own settings.
pub trait StorageAdapter: std::fmt::Debug + Send + Sync {
    /// Validates `settings`, which nothing has checked, and builds the adapter. It does not
    /// read or write the storage, and succeeds when the storage does not exist yet.
    ///
    /// # Errors
    /// [`ConfigError`](crate::ConfigError), the configuration error, holding every problem
    /// found in the settings.
    fn create(settings: RawTable, context: &AdapterContext) -> ConfigResult<Self>
    where
        Self: Sized;
}

/// An adapter that reads Rules.
#[async_trait]
pub trait RuleReader: StorageAdapter {
    /// The whole Rule set, and whether it is stored in canonical form.
    ///
    /// # Errors
    /// [`StorageError`]; content of the wrong shape is [`StorageErrorKind::WrongShape`].
    async fn read_ruleset(&self) -> Result<StoredRuleSet, StorageError>;

    /// The Rule named `id`, or `None` if there is none. `None` does not make the Identifier
    /// free: its number may already have been allocated.
    ///
    /// # Errors
    /// As [`read_ruleset`](Self::read_ruleset); [`StorageErrorKind::Invalid`] if several
    /// stored Rules have `id`, as [`RuleSet::find`] refuses to choose.
    async fn read_rule(&self, id: &RuleId) -> Result<Option<Rule>, StorageError>;
}

/// An adapter that writes Rules.
#[async_trait]
pub trait RuleWriter: StorageAdapter {
    /// Creates the storage, empty.
    ///
    /// # Errors
    /// [`StorageErrorKind::AlreadyExists`], leaving the storage as it was, or
    /// [`StorageErrorKind::WriteFailed`].
    async fn init(&self) -> Result<(), StorageError>;

    /// Replaces the Rule set. Stored content that cannot be read as a Rule set is never
    /// replaced, whether or not the caller read it first. A missing storage is created.
    ///
    /// # Errors
    /// [`StorageError`]; for such content, the error that reading it gives.
    async fn write_ruleset(&self, rules: &RuleSet) -> Result<WriteOutcome, StorageError>;

    /// Adds `rule`, or replaces the Rule with the same Identifier, with the checks of
    /// [`RuleSet::put`].
    ///
    /// # Errors
    /// [`StorageErrorKind::Refused`] for a stored retired Rule that would come back into
    /// use; [`StorageErrorKind::Invalid`] if several stored Rules have the Identifier of
    /// `rule`; otherwise [`StorageError`].
    async fn write_rule(&self, rule: &Rule) -> Result<WriteOutcome, StorageError>;
}

/// What the Source requires of its adapter. Every adapter that reads and writes has it.
pub trait SourceStorage: RuleReader + RuleWriter {}

impl<T: RuleReader + RuleWriter + ?Sized> SourceStorage for T {}
