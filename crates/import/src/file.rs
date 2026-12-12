//! Reading a proposals file from disk, bounded in size, with every failure naming the file.

use std::path::{Path, PathBuf};

use crate::{MAX_FILE_BYTES, Proposals, ProposalsError};

/// Most invalid proposals listed in one error; the rest are counted. A 2 MiB file can hold
/// hundreds of thousands of them.
const LISTED_INVALID: usize = 50;

/// A proposals file is refused. Nothing was changed.
///
/// Displayed as `<path> was not imported, nothing was changed: <reason>`, with every invalid
/// proposal on its own line (the first 50, then a count).
#[derive(Debug)]
pub struct FileError {
    /// The file, as the user named it.
    pub path: PathBuf,
    /// Why it is refused.
    pub kind: FileErrorKind,
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} was not imported, nothing was changed:",
            self.path.display()
        )?;
        // Invalid proposals are listed one per line instead of counted.
        let FileErrorKind::Proposals(ProposalsError::Invalid(items)) = &self.kind else {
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

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.kind)
    }
}

/// Why a proposals file is refused.
#[derive(Debug, thiserror::Error)]
pub enum FileErrorKind {
    /// The file cannot be read as text of at most [`MAX_FILE_BYTES`]: missing, a directory,
    /// too large, not UTF-8, or a disk failure.
    #[error(transparent)]
    Read(rulelink_input::FileError),
    /// The text is not a valid proposals file.
    #[error(transparent)]
    Proposals(ProposalsError),
}

impl FileErrorKind {
    /// Whether the user can fix it by changing the file or the path they named. Only a disk
    /// failure is not theirs.
    #[must_use]
    pub fn is_input(&self) -> bool {
        match self {
            Self::Read(err) => err.is_input(),
            Self::Proposals(_) => true,
        }
    }
}

/// Reads and checks the proposals file at `path`, relative to `root`. Every failure names
/// `path` as given.
///
/// ```
/// use std::path::Path;
///
/// let dir = std::env::temp_dir();
/// let refused = rulelink_import::read_file(&dir, Path::new("no-such-proposals.json")).unwrap_err();
/// assert!(refused.to_string().starts_with("no-such-proposals.json was not imported"));
/// ```
///
/// # Errors
/// [`FileError`] if the file is missing, unreadable, larger than [`MAX_FILE_BYTES`] or not a
/// valid proposals file.
pub fn read_file(root: &Path, path: &Path) -> Result<Proposals, FileError> {
    let refused = |kind| FileError {
        path: path.to_owned(),
        kind,
    };
    let text = rulelink_input::read_file(&root.join(path), MAX_FILE_BYTES)
        .map_err(|err| refused(FileErrorKind::Read(err)))?;
    Proposals::parse(&text).map_err(|err| refused(FileErrorKind::Proposals(err)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InvalidProposal, ProposalProblem};

    fn refusal(root: &Path, path: &Path) -> FileErrorKind {
        match read_file(root, path) {
            Err(FileError { path: named, kind }) => {
                assert_eq!(named, path);
                kind
            }
            Ok(_) => panic!("expected a refusal"),
        }
    }

    #[test]
    fn a_refused_file_keeps_its_cause_and_its_name_as_given() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let root = dir.path();
        assert!(matches!(
            refusal(root, Path::new("missing.json")),
            FileErrorKind::Read(rulelink_input::FileError::NotFound)
        ));
        assert!(matches!(
            refusal(root, Path::new(".")),
            FileErrorKind::Read(rulelink_input::FileError::Directory)
        ));
        std::fs::write(
            root.join("invalid.json"),
            r#"{"proposals": [{"title": "T"}]}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let FileErrorKind::Proposals(ProposalsError::Invalid(items)) =
            refusal(root, Path::new("invalid.json"))
        else {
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
        let err = FileError {
            path: PathBuf::from("p.json"),
            kind: FileErrorKind::Proposals(ProposalsError::Invalid(items)),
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
