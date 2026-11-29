//! Link use cases: where the code cites a Rule.

use rulelink_link::Location;
use rulelink_model::{RuleId, Standing};

use crate::{Error, Workspace};

/// An Identifier of the Source and the places that cite it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// How the Identifier stands in the Source: its Rule, or retired without one.
    pub standing: Standing,
    /// The Annotations that cite it, sorted by path then line.
    pub locations: Vec<Location>,
}

/// Finds the code locations that cite `id`.
///
/// Scans only if the Source knows the Identifier, as one Rule or as a Retired identifier, so
/// an unknown or shared one fails before any file is read.
///
/// # Errors
/// [`Error::Input`] if the Source does not know `id`, [`Error::Config`] if the exclusion
/// patterns cannot be combined, [`Error::Source`] for a missing, invalid or unsupported
/// Source or one where several Rules have `id`, [`Error::Internal`] if a file cannot be read.
pub async fn locate(project: &Workspace, id: &RuleId) -> Result<Located, Error> {
    let rule_set = crate::rules::read_source(project).await?;
    let standing = rule_set
        .standing(id)
        .map_err(|shared| crate::rules::in_rules_file(project, &shared))?
        .ok_or_else(|| Error::Input(format!("{id} is not a Rule of this project")))?;
    let index = rulelink_adapter_scan_fs::scan(project.root(), project.scan_exclude()?)?;
    Ok(Located {
        standing,
        locations: index.locations(id),
    })
}
