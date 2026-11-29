//! Check use case: the Findings of a project.

use std::path::PathBuf;

use rulelink_adapter_sdk::{StorageErrorKind, StoredRuleSet};
use rulelink_check::{CheckReportV1, Report, Source};

use crate::{Error, Workspace};

/// Result of [`run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// The Source, as `rulelink.toml` names it (relative to the project root).
    pub source_path: PathBuf,
    /// The Findings.
    pub report: Report,
}

impl Checked {
    /// The report in the form published for programs to read.
    #[must_use]
    pub fn report_v1(&self) -> CheckReportV1 {
        CheckReportV1::new(&self.report, &self.source_path)
    }
}

/// Reports the Findings of the project. Reads only.
///
/// A Source of the wrong shape is a Finding, not an error.
///
/// # Errors
/// [`Error::Config`] if the exclusion patterns cannot be combined, [`Error::Source`] for a
/// Source that is missing, unreadable, not JSON or of an unsupported format,
/// [`Error::Internal`] if a file cannot be read.
pub async fn run(project: &Workspace) -> Result<Checked, Error> {
    let source_path = project.source_path()?;
    // Every other failure ends the command here, before the code is scanned.
    let read = match project.source().read_ruleset().await {
        Ok(stored) => Ok(stored),
        Err(error) => match error.kind() {
            StorageErrorKind::WrongShape { detail, line } => Err((detail.clone(), *line)),
            _ => return Err(error.into()),
        },
    };
    let links = rulelink_adapter_scan_fs::scan(project.root(), project.scan_exclude()?)?;
    let source = match &read {
        Ok(StoredRuleSet { rules, canonical }) => Source::Rules {
            rules,
            canonical: *canonical,
        },
        Err((detail, line)) => Source::WrongShape {
            detail,
            line: *line,
        },
    };
    Ok(Checked {
        report: rulelink_check::check(source, &links, project.check_levels()?),
        source_path: source_path.to_path_buf(),
    })
}
