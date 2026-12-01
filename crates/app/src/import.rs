//! Import use case: bring the proposals of a file into the Source.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use rulelink_import::{MAX_FILE_BYTES, Proposals};

pub use rulelink_import::{
    Imported, InvalidProposal, Outcome, ProposalProblem, ProposalsError, SameStatement,
};

use crate::rules::read_source;
use crate::{Error, Workspace};

/// Imports the proposals of the file at `path` into the Source as `proposed` Rules, and
/// returns what became of each one, in file order. With `dry_run`, or when no Rule is
/// created, the Source is not written.
///
/// # Errors
/// [`Error::Import`] if the file is missing, unreadable, larger than
/// [`MAX_FILE_BYTES`] or not a valid proposals file, with the cause as an [`ImportErrorKind`];
/// [`Error::Source`] for a missing, invalid or unsupported Source, one that cannot be written,
/// or if no Identifier is left. Nothing is written on error.
pub async fn file(project: &Workspace, path: &Path, dry_run: bool) -> Result<Vec<Outcome>, Error> {
    let proposals = read_proposals(path)?;
    let prefix = project.id_prefix()?;
    let mut rule_set = read_source(project).await?;
    let outcomes = rulelink_import::import(&mut rule_set, prefix, proposals)?;
    if !dry_run && outcomes.iter().any(Outcome::is_created) {
        project.source().write_ruleset(&rule_set).await?;
    }
    Ok(outcomes)
}

/// Most invalid proposals listed in one error; the rest are counted. A 2 MiB file can hold
/// hundreds of thousands of them.
const LISTED_INVALID: usize = 50;

/// The proposals file named by the user is refused. Nothing was changed.
///
/// Displayed as `<path> was not imported, nothing was changed: <reason>`, with every invalid
/// proposal on its own line (the first [`LISTED_INVALID`], then a count).
#[derive(Debug)]
pub struct ImportError {
    /// The file, as the user named it.
    pub path: PathBuf,
    /// Why it is refused.
    pub kind: ImportErrorKind,
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} was not imported, nothing was changed:",
            self.path.display()
        )?;
        // Invalid proposals are listed one per line instead of counted.
        let ImportErrorKind::Proposals(ProposalsError::Invalid(items)) = &self.kind else {
            return write!(f, " {}", self.kind);
        };
        for item in items.iter().take(LISTED_INVALID) {
            write!(f, "\n  {item}")?;
        }
        match items.len().checked_sub(LISTED_INVALID) {
            Some(more) if more > 0 => write!(f, "\n  and {more} more invalid proposal(s)"),
            _ => Ok(()),
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.kind)
    }
}

/// Why a proposals file is refused.
#[derive(Debug, thiserror::Error)]
pub enum ImportErrorKind {
    /// No file at the path.
    #[error("the file was not found")]
    NotFound,
    /// The file exists but cannot be opened.
    #[error("the file cannot be read: permission denied")]
    PermissionDenied,
    /// The path names a directory.
    #[error("it is a directory, not a file")]
    Directory,
    /// The file is larger than `max` bytes.
    #[error("the file is larger than {} MiB ({max} bytes)", max / (1024 * 1024))]
    TooLarge {
        /// Largest accepted size, in bytes ([`MAX_FILE_BYTES`]).
        max: u64,
    },
    /// The file is not UTF-8 text.
    #[error("the file is not UTF-8 text")]
    NotUtf8,
    /// The text is not a valid proposals file.
    #[error(transparent)]
    Proposals(ProposalsError),
}

/// Reads and checks the proposals file. Every failure names it.
fn read_proposals(path: &Path) -> Result<Proposals, Error> {
    let text = read_bounded(path)?;
    Proposals::parse(&text).map_err(|err| refused(path, ImportErrorKind::Proposals(err)))
}

/// The text of the file, at most [`MAX_FILE_BYTES`] long.
fn read_bounded(path: &Path) -> Result<String, Error> {
    let too_large = || {
        refused(
            path,
            ImportErrorKind::TooLarge {
                max: MAX_FILE_BYTES,
            },
        )
    };
    // A file the user named but cannot open is their input; any other failure is not.
    let unreadable = |err: std::io::Error| match err.kind() {
        std::io::ErrorKind::NotFound => refused(path, ImportErrorKind::NotFound),
        std::io::ErrorKind::PermissionDenied => refused(path, ImportErrorKind::PermissionDenied),
        _ => Error::Internal(format!("cannot read {}: {err}", path.display())),
    };
    let metadata = std::fs::metadata(path).map_err(unreadable)?;
    if metadata.is_dir() {
        return Err(refused(path, ImportErrorKind::Directory));
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err(too_large());
    }
    // Bounded again while reading: the file may grow, or not report its size.
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(unreadable)?;
    if u64::try_from(bytes.len()).map_or(true, |len| len > MAX_FILE_BYTES) {
        return Err(too_large());
    }
    String::from_utf8(bytes).map_err(|_| refused(path, ImportErrorKind::NotUtf8))
}

fn refused(path: &Path, kind: ImportErrorKind) -> Error {
    Error::Import(ImportError {
        path: path.to_owned(),
        kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(path: &Path) -> ImportErrorKind {
        match read_proposals(path) {
            Err(Error::Import(ImportError { path: named, kind })) => {
                assert_eq!(named, path);
                kind
            }
            other => panic!("expected an import error, got {other:?}"),
        }
    }

    #[test]
    fn a_refused_file_keeps_its_cause() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(
            refusal(&dir.path().join("missing.json")),
            ImportErrorKind::NotFound
        ));
        assert!(matches!(refusal(dir.path()), ImportErrorKind::Directory));

        let invalid = dir.path().join("invalid.json");
        std::fs::write(&invalid, r#"{"proposals": [{"title": "T"}]}"#)
            .unwrap_or_else(|e| panic!("{e}"));
        let ImportErrorKind::Proposals(ProposalsError::Invalid(items)) = refusal(&invalid) else {
            panic!("expected invalid proposals");
        };
        assert!(matches!(
            items.as_slice(),
            [InvalidProposal {
                number: 1,
                problem: ProposalProblem::WrongShape(_)
            }]
        ));
    }

    #[test]
    fn invalid_proposals_are_listed_below_the_file_then_counted() {
        let items = (1..=LISTED_INVALID + 2)
            .map(|number| InvalidProposal {
                number,
                problem: ProposalProblem::NotAnObject { what: "a proposal" },
            })
            .collect();
        let err = ImportError {
            path: PathBuf::from("p.json"),
            kind: ImportErrorKind::Proposals(ProposalsError::Invalid(items)),
        };
        let text = err.to_string();
        assert!(
            text.starts_with(
                "p.json was not imported, nothing was changed:\n  proposal 1: a proposal must be a JSON object\n"
            ),
            "{text}"
        );
        assert!(
            text.ends_with("\n  and 2 more invalid proposal(s)"),
            "{text}"
        );
    }
}
