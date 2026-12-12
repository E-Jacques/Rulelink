//! Import of rules from files and external sources.
//!
//! In this version, one format: the proposals file. [`Proposals::parse`] checks a file's
//! text, then [`import`] turns each proposal into a `proposed` Rule unless its statement is
//! already known. Imported text is data: it is stored, never interpreted.

mod error;
mod file;
mod proposals;
mod reconcile;

pub use error::{InvalidProposal, ProposalProblem, ProposalsError};
pub use file::{FileError, FileErrorKind, read_file};
pub use proposals::{MAX_FILE_BYTES, Proposals};
pub use reconcile::{Imported, Outcome, SameStatement, import};
