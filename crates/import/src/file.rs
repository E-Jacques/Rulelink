//! Reading a proposals file from disk, bounded in size, with every failure naming the file.

use std::fs::File;
use std::io::Read;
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
    /// Reading failed for another reason than the user's input, such as a disk error.
    #[error("the file cannot be read: {0}")]
    Io(std::io::Error),
}

impl FileErrorKind {
    /// Whether the user can fix it by changing the file or the path they named. Only
    /// [`Io`](Self::Io) is not theirs.
    #[must_use]
    pub fn is_input(&self) -> bool {
        !matches!(self, Self::Io(_))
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
    let text = read_bounded(&root.join(path)).map_err(refused)?;
    Proposals::parse(&text).map_err(|err| refused(FileErrorKind::Proposals(err)))
}

/// The text of the file, at most [`MAX_FILE_BYTES`] long.
fn read_bounded(path: &Path) -> Result<String, FileErrorKind> {
    let too_large = || FileErrorKind::TooLarge {
        max: MAX_FILE_BYTES,
    };
    // A file the user named but cannot open is their input; any other failure is not.
    let unreadable = |err: std::io::Error| match err.kind() {
        std::io::ErrorKind::NotFound => FileErrorKind::NotFound,
        std::io::ErrorKind::PermissionDenied => FileErrorKind::PermissionDenied,
        _ => FileErrorKind::Io(err),
    };
    let metadata = std::fs::metadata(path).map_err(unreadable)?;
    if metadata.is_dir() {
        return Err(FileErrorKind::Directory);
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
    String::from_utf8(bytes).map_err(|_| FileErrorKind::NotUtf8)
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
            FileErrorKind::NotFound
        ));
        assert!(matches!(
            refusal(root, Path::new(".")),
            FileErrorKind::Directory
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
