//! Adapter contract: traits, protocol types and conformance kit.
//!
//! A Storage adapter implements [`StorageAdapter`], then [`RuleReader`] and [`RuleWriter`]
//! for what it can do. All report the same [`StorageError`].
//!
//! Each adapter parses and validates its own settings: it declares one [`Property`] for each
//! and runs them through a [`TableParser`]. A Storage adapter does so in
//! [`StorageAdapter::create`]; the scanner exposes the result as an [`AdapterConfig`].
//!
//! A Recipe implements [`Recipe`]: the core runs it Step by Step (module `recipe`, apart
//! from the storage contract).

mod error;
mod map;
mod path;
mod recipe;
mod report;
mod storage;
mod suggest;
mod table;
mod value;

pub use error::Error;
pub use map::{ConfigMap, Property, UndeclaredProperty};
pub use path::{OutsideProject, ProjectPath};
pub use recipe::{
    Answer, Candidate, CandidateReceiver, Change, Choice, Destination, Entry, Event, History, Memo,
    Next, Preparation, Question, QuestionId, QuestionKind, Received, ReceivedAs, Recipe,
    RecipeContext, RecipeError, SameAs, Step, Summary,
};
pub use report::{ConfigError, ConfigResult, Problem, Warning, WithWarnings};
pub use storage::{
    AdapterContext, CancellationToken, RuleReader, RuleWriter, SourceStorage, StorageAdapter,
    StorageError, StorageErrorKind, StoredRuleSet, WriteOutcome,
};
pub use table::{TableParser, combine};
pub use value::{RawTable, RawValue, is_extension, required_text};

/// The settings of one scanner adapter.
///
/// ```
/// use rulelink_adapter_sdk::{AdapterConfig, ConfigMap, ConfigResult, RawTable, TableParser};
///
/// struct Memory;
///
/// impl AdapterConfig for Memory {
///     fn kind(&self) -> &'static str {
///         "memory"
///     }
///
///     fn parse(&self, table: RawTable) -> ConfigResult<ConfigMap> {
///         TableParser::new(table).finish()
///     }
/// }
/// ```
pub trait AdapterConfig: Sync {
    /// The name a user selects the adapter by.
    fn kind(&self) -> &'static str;

    /// Parses and validates the adapter's section, refusing the names it does not know.
    ///
    /// # Errors
    /// [`ConfigError`] holding every problem found.
    fn parse(&self, table: RawTable) -> ConfigResult<ConfigMap>;
}
