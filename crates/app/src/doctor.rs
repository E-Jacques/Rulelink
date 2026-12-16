//! Doctor use case: is the Source of an accepted configuration usable?
//!
//! The configuration is checked by [`Workspace::open`], which lists every problem it finds.

use std::path::Path;

use rulelink_adapter_sdk::StorageErrorKind;

use crate::{Error, Workspace};

/// Checks that the Source can be read, and returns its path as `rulelink.toml` names it
/// (relative to the project root). Reads only.
///
/// A Source that is JSON of the wrong shape is not a setup problem: `check` reports it as
/// `RL100`, with the line.
///
/// With a Remote, its state was read when the project was opened: this returns what output
/// names it by.
///
/// # Errors
/// [`Error::Source`] for a Source that is missing, unreadable, not JSON or of an unsupported
/// format.
pub async fn source(project: &Workspace) -> Result<&Path, Error> {
    let Ok(source) = project.local_source() else {
        return project.source_path();
    };
    match source.read_ruleset().await {
        Ok(_) => {}
        Err(error) if matches!(error.kind(), StorageErrorKind::WrongShape { .. }) => {}
        Err(error) => return Err(error.into()),
    }
    project.source_path()
}
