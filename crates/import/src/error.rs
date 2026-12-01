use rulelink_model::DraftError;

/// A text is not a proposals file Rulelink can import. Nothing of it is imported.
#[derive(Debug, thiserror::Error)]
pub enum ProposalsError {
    /// The text starts with a UTF-8 byte order mark, which JSON does not allow.
    #[error("the file starts with a byte order mark: save it as UTF-8 without a byte order mark")]
    ByteOrderMark,
    /// The text is not a JSON object.
    #[error("the file must be a JSON object with a `proposals` list")]
    NotAnObject,
    /// The text is not JSON. The message gives the line and column.
    #[error("{0}")]
    Malformed(serde_json::Error),
    /// The JSON is not `{"proposals": [...]}` (with an optional `$schema`). The message gives
    /// the line and column.
    #[error("{0}")]
    WrongShape(serde_json::Error),
    /// At least one proposal is invalid: each one is listed, in file order.
    #[error("{} invalid proposal(s)", .0.len())]
    Invalid(Vec<InvalidProposal>),
}

/// Why one proposal is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("proposal {number}: {problem}")]
pub struct InvalidProposal {
    /// Position of the proposal in the file, from 1.
    pub number: usize,
    /// What is wrong, naming the key or value at fault.
    pub problem: ProposalProblem,
}

/// What is wrong with one proposal.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProposalProblem {
    /// The proposal, its `scope` or its `origin` is not a JSON object.
    #[error("{what} must be a JSON object")]
    NotAnObject {
        /// The value at fault: `a proposal`, `` `scope` `` or `` `origin` ``.
        what: &'static str,
    },
    /// A key is unknown, missing, repeated, `null` or of the wrong type. The message is
    /// serde's, without a position: it would count from the start of the proposal.
    #[error("{0}")]
    WrongShape(String),
    /// A value is refused as `rulelink rules add` refuses it.
    #[error(transparent)]
    Draft(#[from] DraftError),
}
