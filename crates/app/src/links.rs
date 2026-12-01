//! Link use cases: where the code cites a Rule.

use std::path::PathBuf;

use rulelink_adapter_scan_fs::Target;
use rulelink_link::{Cited, Location};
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

/// The Rules that the code under `paths` cites, in Identifier order, each with the places
/// under `paths` that cite it.
///
/// A path is relative to the project root, or absolute. A file is read even if the scan
/// skips it elsewhere; a directory is walked as for `check`. Every path is checked before the
/// Source is read.
///
/// # Errors
/// [`Error::Input`] for a path that does not exist, leads outside the project, or names
/// neither a file nor a directory, [`Error::Config`] if the exclusion patterns cannot be
/// combined, [`Error::Source`] for a missing, invalid or unsupported Source or one where
/// several Rules have a cited Identifier, [`Error::Internal`] if the project or a file
/// cannot be read.
pub async fn context(project: &Workspace, paths: &[PathBuf]) -> Result<Vec<Cited>, Error> {
    let targets = paths
        .iter()
        .map(|path| Target::resolve(project.root(), path))
        .collect::<Result<Vec<_>, _>>()?;
    let rule_set = crate::rules::read_source(project).await?;
    let index =
        rulelink_adapter_scan_fs::scan_targets(project.root(), project.scan_exclude()?, &targets)?;
    rulelink_link::cited_rules(&rule_set, &index)
        .map_err(|shared| crate::rules::in_rules_file(project, &shared))
}
