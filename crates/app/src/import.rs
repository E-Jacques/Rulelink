//! Import use case: bring the proposals of a file into the Source.

use std::fmt::Display;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use rulelink_import::{MAX_FILE_BYTES, Proposals, ProposalsError};

pub use rulelink_import::{Imported, Outcome, SameStatement};

use crate::rules::read_source;
use crate::{Error, Workspace};

/// Imports the proposals of the file at `path` into the Source as `proposed` Rules, and
/// returns what became of each one, in file order. With `dry_run`, or when no Rule is
/// created, the Source is not written.
///
/// # Errors
/// [`Error::Input`] if the file is missing, unreadable, larger than
/// [`MAX_FILE_BYTES`] or not a valid proposals file (listing every invalid proposal);
/// [`Error::Source`] for a missing, invalid or unsupported Source, one that cannot be written,
/// or if no Identifier is left. Nothing is written on error.
pub async fn file(project: &Workspace, path: &Path, dry_run: bool) -> Result<Vec<Outcome>, Error> {
    let proposals = read_proposals(path)?;
    let prefix = project.id_prefix()?;
    let mut rule_set = read_source(project).await?;
    let outcomes = rulelink_import::import(&mut rule_set, prefix, proposals)?;
    let created = outcomes
        .iter()
        .any(|o| matches!(o.result, Imported::Created(_)));
    if created && !dry_run {
        project.source().write_ruleset(&rule_set).await?;
    }
    Ok(outcomes)
}

/// Most invalid proposals listed in one error; the rest are counted. A 2 MiB file can hold
/// hundreds of thousands of them.
const LISTED_INVALID: usize = 50;

/// Reads and checks the proposals file. Every failure names it.
fn read_proposals(path: &Path) -> Result<Proposals, Error> {
    let text = read_bounded(path)?;
    Proposals::parse(&text).map_err(|err| match err {
        ProposalsError::Invalid(items) => {
            let mut lines: Vec<String> = items
                .iter()
                .take(LISTED_INVALID)
                .map(|item| format!("\n  {item}"))
                .collect();
            if let Some(more) = items.len().checked_sub(LISTED_INVALID).filter(|n| *n > 0) {
                lines.push(format!("\n  and {more} more invalid proposal(s)"));
            }
            Error::Input(format!("{}:{}", not_imported(path), lines.concat()))
        }
        ProposalsError::ByteOrderMark
        | ProposalsError::NotAnObject
        | ProposalsError::Malformed(_)
        | ProposalsError::WrongShape(_) => refused(path, &err),
    })
}

/// The text of the file, at most [`MAX_FILE_BYTES`] long.
fn read_bounded(path: &Path) -> Result<String, Error> {
    let too_large = || {
        let mib = MAX_FILE_BYTES / (1024 * 1024);
        refused(
            path,
            &format_args!("the file is larger than {mib} MiB ({MAX_FILE_BYTES} bytes)"),
        )
    };
    // A file the user named but cannot open is their input; any other failure is not.
    let unreadable = |err: std::io::Error| match err.kind() {
        std::io::ErrorKind::NotFound => refused(path, &"the file was not found"),
        std::io::ErrorKind::PermissionDenied => {
            refused(path, &"the file cannot be read: permission denied")
        }
        _ => Error::Internal(format!("cannot read {}: {err}", path.display())),
    };
    let metadata = std::fs::metadata(path).map_err(unreadable)?;
    if metadata.is_dir() {
        return Err(refused(path, &"it is a directory, not a file"));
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
    String::from_utf8(bytes).map_err(|_| refused(path, &"the file is not UTF-8 text"))
}

fn refused(path: &Path, reason: &dyn Display) -> Error {
    Error::Input(format!("{}: {reason}", not_imported(path)))
}

fn not_imported(path: &Path) -> String {
    format!("{} was not imported, nothing was changed", path.display())
}
