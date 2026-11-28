//! The failures of the JSON file, in the categories every Storage adapter shares.

use std::io;
use std::path::Path;

use rulelink_adapter_sdk::{StorageError, StorageErrorKind};
use rulelink_model::PutError;

use crate::shape::WrongShape;

fn failure(kind: StorageErrorKind, path: &Path, message: String) -> StorageError {
    StorageError::new(kind, path.display().to_string(), message)
}

/// Classifies a failure to read the Source file at `path`.
pub(crate) fn from_read(path: &Path, err: &io::Error) -> StorageError {
    match err.kind() {
        io::ErrorKind::NotFound => failure(
            StorageErrorKind::NotFound,
            path,
            format!("source file {} not found", path.display()),
        ),
        io::ErrorKind::InvalidData => invalid(path, "not valid UTF-8"),
        _ => failure(
            StorageErrorKind::ReadFailed,
            path,
            format!("cannot read source file {}: {err}", path.display()),
        ),
    }
}

/// The content of the Source file at `path` is refused, for `why`.
pub(crate) fn invalid(path: &Path, why: impl std::fmt::Display) -> StorageError {
    failure(
        StorageErrorKind::Invalid,
        path,
        format!("source file {} is invalid: {why}", path.display()),
    )
}

/// The file is JSON, but not of the shape of a Source. The message is that of any invalid
/// content.
pub(crate) fn wrong_shape(path: &Path, shape: WrongShape) -> StorageError {
    let message = invalid(path, &shape.detail).to_string();
    let WrongShape { detail, line } = shape;
    failure(StorageErrorKind::WrongShape { detail, line }, path, message)
}

pub(crate) fn unsupported_format(path: &Path, found: u64, expected: u32) -> StorageError {
    failure(
        StorageErrorKind::Invalid,
        path,
        format!(
            "source file {} has unsupported format {found}, expected {expected}",
            path.display()
        ),
    )
}

pub(crate) fn already_exists(path: &Path) -> StorageError {
    failure(
        StorageErrorKind::AlreadyExists,
        path,
        format!("source file {} already exists", path.display()),
    )
}

pub(crate) fn write_failed(path: &Path, err: &io::Error) -> StorageError {
    failure(
        StorageErrorKind::WriteFailed,
        path,
        format!("cannot write source file {}: {err}", path.display()),
    )
}

/// A Rule could not be saved: the change is refused, or the stored content is at fault.
pub(crate) fn from_put(path: &Path, err: PutError) -> StorageError {
    match err {
        PutError::Retired(_) => failure(
            StorageErrorKind::Refused,
            path,
            format!("cannot save to source file {}: {err}", path.display()),
        ),
        PutError::Shared(_) => invalid(path, err),
    }
}
