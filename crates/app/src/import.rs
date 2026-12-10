//! Import use case: bring the proposals of a file into the Source.

use std::path::Path;

pub use rulelink_import::{
    FileError as ImportError, FileErrorKind as ImportErrorKind, Imported, InvalidProposal, Outcome,
    ProposalProblem, ProposalsError, SameStatement,
};

use crate::rules::read_source;
use crate::{Error, Workspace};

/// Imports the proposals of the file at `path` into the Source as `proposed` Rules, and
/// returns what became of each one, in file order. With `dry_run`, or when no Rule is
/// created, the Source is not written.
///
/// # Errors
/// [`Error::Import`] if the file is missing, unreadable, larger than
/// 2 MiB or not a valid proposals file, with the cause as an [`ImportErrorKind`];
/// [`Error::Source`] for a missing, invalid or unsupported Source, one that cannot be written,
/// or if no Identifier is left. Nothing is written on error.
pub async fn file(project: &Workspace, path: &Path, dry_run: bool) -> Result<Vec<Outcome>, Error> {
    let proposals = rulelink_import::read_file(project.root(), path).map_err(Error::import)?;
    let prefix = project.id_prefix()?;
    let mut rule_set = read_source(project).await?;
    let outcomes = rulelink_import::import(&mut rule_set, prefix, proposals)?;
    if !dry_run && outcomes.iter().any(Outcome::is_created) {
        project.source().write_ruleset(&rule_set).await?;
    }
    Ok(outcomes)
}
