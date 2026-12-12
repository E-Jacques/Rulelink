//! Import of rules from files and external sources.
//!
//! [`Proposals::parse`] checks the text of a proposals file; [`RegexExtractor`] finds the
//! Rules written in the text of an item, such as a Jira issue, and
//! [`Proposals::from_candidates`] checks them. Then [`import`] turns each proposal into a
//! `proposed` Rule unless its statement is already known. Imported text is data: it is
//! stored, never interpreted.

mod error;
mod extract;
mod file;
mod proposals;
mod reconcile;

pub use error::{InvalidProposal, ProposalProblem, ProposalsError};
pub use extract::{Candidate, PatternError, Refused, RegexExtractor};
pub use file::{FileError, FileErrorKind, read_file};
pub use proposals::{MAX_FILE_BYTES, Proposals};
pub use reconcile::{Imported, Outcome, SameStatement, import};
