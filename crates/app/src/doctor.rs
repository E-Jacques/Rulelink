//! Doctor use case: is the project set up so that the other commands can run?

use std::path::{Path, PathBuf};

use rulelink_adapter_sdk::{CancellationToken, StorageErrorKind};

use crate::{Error, Workspace};

/// What [`run`] found when nothing is wrong.
#[derive(Debug)]
pub struct Diagnosis {
    /// The Source, as `rulelink.toml` names it (relative to the project root).
    pub source_path: PathBuf,
    /// What `rulelink.toml` warns about. The setup is healthy; these are not problems.
    pub warnings: Vec<rulelink_adapter_sdk::Warning>,
}

/// Diagnoses the setup of the project in `root`. Reads only.
///
/// The configuration is checked as a whole, so every problem in it is reported together. The
/// Source is looked at only once the configuration is valid: an invalid one may hide which
/// Source is meant. A Source of the wrong shape is not a setup problem: that is `check`'s
/// `RL100`.
///
/// # Errors
/// [`Error::Config`] for a missing, unreadable or invalid `rulelink.toml`, listing every
/// problem found; [`Error::Source`] for a Source that is missing, unreadable, not JSON or of
/// an unsupported format.
pub async fn run(root: &Path, cancel: &CancellationToken) -> Result<Diagnosis, Error> {
    let opened = Workspace::open(root, cancel)?;
    let project = opened.value;
    match project.source().read_ruleset().await {
        Ok(_) => {}
        Err(error) if matches!(error.kind(), StorageErrorKind::WrongShape { .. }) => {}
        Err(error) => return Err(error.into()),
    }
    Ok(Diagnosis {
        source_path: project.source_path()?.to_path_buf(),
        warnings: opened.warnings,
    })
}
