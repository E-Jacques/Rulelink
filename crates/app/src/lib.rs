//! Application layer: use cases, wiring and process runtime skeleton.

pub mod checks;
pub mod doctor;
mod error;
pub mod init;
pub mod links;
mod project;
pub mod recipe;
pub mod remote;
pub mod rules;
pub mod runtime;
mod workspace;

pub use error::{ConfigError, Error, InputError, SourceError};
/// Reading outside input within a size limit, for the applications.
pub use rulelink_input as input;
pub use workspace::Workspace;

pub use rulelink_adapter_remote::{Flow, Notice};

// The causes those errors hold, so a caller can match them.
pub use rulelink_adapter_scan_fs::{Error as ScanError, TargetError};
pub use rulelink_adapter_sdk::{
    ConfigError as SettingsError, Problem, StorageError, StorageErrorKind,
};
pub use rulelink_config::Error as LoadError;
pub use rulelink_model::{
    Action, AddError, BlankRuleId, BlankSearchText, DraftError, EditError, InvalidIdPrefix,
    LifecycleError, SharedIdentifier,
};

pub use rulelink_adapter_sdk::{Warning, WithWarnings, WriteOutcome};
pub use rulelink_check::{CheckReportV1, CodeCheck, Finding, Place, Severity};
pub use rulelink_config::DEFAULT_ID_PREFIX;
pub use rulelink_link::{Citation, Cited, ContextReportV1, Location, citations};
pub use rulelink_model::{Rule, RuleDraft, RuleEdit, RuleId, RuleSet, RuleStatus, SearchText};
