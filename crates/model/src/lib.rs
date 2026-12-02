//! Core domain model of Rulelink: rules, identifiers, statuses and links.

mod draft;
mod error;
mod id_prefix;
mod identifier;
mod lifecycle;
mod put;
mod rule;
mod ruleset;
mod search;
mod sequences;

pub use draft::{RuleDraft, RuleEdit, TITLE_MAX_CHARS};
pub use error::{
    AddError, BlankRuleId, BlankSearchText, DraftError, EditError, Error, InvalidIdPrefix,
    LifecycleError, PutError, SharedIdentifier, UnknownStatus,
};
pub use id_prefix::{DEFAULT_ID_PREFIX, IdPrefix};
pub use identifier::Standing;
pub use rule::{Origin, Rule, RuleId, RuleStatus, Scope};
pub use ruleset::{FORMAT_VERSION, RuleSet};
pub use search::{SearchText, StatementKey};
