/// The Identifier prefix is malformed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "invalid Identifier prefix `{0}`: use upper-case letters, digits and `_`, starting with a letter"
)]
pub struct InvalidIdPrefix(pub String);

/// An Identifier given on the command line is blank.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{field} must not be empty or blank")]
pub struct BlankRuleId {
    /// Name of the offending value.
    pub field: &'static str,
}

/// A value given for a new Rule is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DraftError {
    /// A required text value is empty once trimmed.
    #[error("{field} must not be empty or blank")]
    Empty {
        /// Name of the offending value.
        field: &'static str,
    },
    /// The title is longer than allowed.
    #[error("title is too long: {len} characters, at most {max} are allowed")]
    TitleTooLong {
        /// Length of the stored title, in characters.
        len: usize,
        /// Maximum length.
        max: usize,
    },
    /// A text value holds a control character other than a line feed or a tab. Shown as a
    /// code point, so the message never carries the character itself.
    #[error(
        "{field} holds the control character U+{:04X}: only line breaks and tabs are allowed",
        u32::from(*found)
    )]
    ControlCharacter {
        /// Name of the offending value.
        field: &'static str,
        /// The first control character found.
        found: char,
    },
    /// A list value appears twice.
    #[error("{field} lists `{value}` more than once")]
    Duplicate {
        /// Name of the offending value.
        field: &'static str,
        /// The repeated value.
        value: String,
    },
}

use crate::{RuleId, RuleStatus};

/// A lifecycle command is refused. Every variant names the value or Rule at fault.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LifecycleError {
    /// No Rule has this Identifier.
    #[error("no Rule has the Identifier `{0}`: run `rulelink rules list` to see the Identifiers")]
    RuleNotFound(RuleId),
    /// The Rule is not in the status the transition starts from.
    #[error("cannot {action} {id}: it is {status}, but a {required} Rule is required")]
    TransitionRefused {
        /// The Rule.
        id: RuleId,
        /// Its current status.
        status: RuleStatus,
        /// The only status the transition accepts.
        required: RuleStatus,
        /// The refused action (`approve`, `reject`, `obsolete`, `edit`).
        action: &'static str,
    },
    /// The replacement Rule does not exist.
    #[error(
        "cannot record `{0}` as the replacement (--superseded-by): no Rule has this Identifier; run `rulelink rules list` to see the Identifiers"
    )]
    ReplacementNotFound(RuleId),
    /// A Rule cannot replace itself.
    #[error("{0} cannot be its own replacement")]
    SelfReplacement(RuleId),
    /// Several Rules have the Identifier, so the one to change is unknown. The rules file is
    /// at fault.
    #[error(
        "cannot {action} {id}: several Rules in the rules file have this Identifier; if they are one Rule, keep one of them; otherwise give the newer Rule a new Identifier and fix its citations"
    )]
    SharedIdentifier {
        /// The Identifier.
        id: RuleId,
        /// The refused action (`approve`, `reject`, `obsolete`, `edit`).
        action: &'static str,
    },
    /// The Rule to approve has an Identifier listed as retired. The rules file is at fault.
    #[error(
        "cannot approve {0}: the rules file lists it as retired, and a Retired identifier is never used again; reject the Rule, or give it an Identifier never used before"
    )]
    ListedAsRetired(RuleId),
}

/// [`RuleSet::edit`](crate::RuleSet::edit) refuses to change a Rule.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    /// The Rule does not exist, is not `proposed`, or several Rules have its Identifier.
    #[error(transparent)]
    Refused(LifecycleError),
    /// A `--related` Identifier names no Rule of the Source.
    #[error(
        "cannot record `{0}` as a related Rule (--related): no Rule has this Identifier; run `rulelink rules list` to see the Identifiers"
    )]
    UnknownRelated(RuleId),
    /// The Rule is given as related to itself.
    #[error("{0} cannot be related to itself: remove {0} from --related")]
    SelfRelated(RuleId),
}

/// Several Rules have the Identifier, so none of them is the Rule it names. The rules file is
/// at fault.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "several Rules in the rules file have the Identifier {0}; if they are one Rule, keep one of them; otherwise give the newer Rule a new Identifier and fix its citations"
)]
pub struct SharedIdentifier(pub RuleId);

/// Errors raised by `rulelink-model` outside input validation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The requested capability is not implemented yet.
    #[error("not implemented: {0}")]
    NotImplemented(&'static str),
}

/// A new Rule cannot be added to the Source.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddError {
    /// No more Identifiers can be allocated for the prefix: the Source is full.
    #[error("no Identifier is left for prefix `{0}`")]
    IdentifierSpaceExhausted(String),
    /// A `--related` Identifier names no Rule of the Source.
    #[error(
        "cannot record `{0}` as a related Rule (--related): no Rule has this Identifier; run `rulelink rules list` to see the Identifiers"
    )]
    UnknownRelated(RuleId),
}

/// A status given by the user is not one of the four.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown status `{value}`: use proposed, validated, obsolete or rejected")]
pub struct UnknownStatus {
    /// The value as typed.
    pub value: String,
}

/// The text to search for is empty once trimmed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the search text must not be empty or blank")]
pub struct BlankSearchText;

/// [`RuleSet::put`](crate::RuleSet::put) refuses to save a Rule.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PutError {
    /// The save would use a Retired identifier again: for a Rule that is no longer stored, or
    /// to put the retired Rule back into use.
    #[error(
        "{0} is a Retired identifier: it cannot name another Rule, and its Rule cannot come back into use; add a new Rule instead"
    )]
    Retired(RuleId),
    /// Several stored Rules have the Identifier, so the one to replace is unknown.
    #[error(
        "{0} is the Identifier of several entries: if they are one Rule, keep one of them; otherwise give the newer Rule a new Identifier and fix its citations"
    )]
    Shared(RuleId),
}
