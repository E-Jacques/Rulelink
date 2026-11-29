//! `init`: create the configuration and an empty Source.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;

use rulelink_adapter_sdk::{CancellationToken, StorageErrorKind};
use rulelink_config::{CONFIG_FILE, DEFAULT_SOURCE_PATH, IdPrefix};

use crate::{Error, Workspace};

/// Initialises Rulelink in `root`. Refuses, changing nothing, if a setup already exists.
///
/// The configuration is written first, as it says which adapter creates the Source. If that
/// fails, only the configuration just written is removed.
///
/// # Errors
/// Returns [`Error::Config`] for an invalid prefix or an existing setup, [`Error::Source`] if
/// the Source cannot be written, and [`Error::Internal`] on other I/O failures.
pub async fn init(root: &Path, prefix: &str, cancel: &CancellationToken) -> Result<(), Error> {
    let prefix = IdPrefix::parse(prefix).map_err(|e| Error::Config(e.to_string()))?;
    let config_path = root.join(CONFIG_FILE);
    write_new(&config_path, &rulelink_config::render_initial(&prefix)).map_err(|e| {
        match e.kind() {
            ErrorKind::AlreadyExists => already_initialised(CONFIG_FILE),
            _ => internal(e),
        }
    })?;
    let created = create_source(root, cancel).await;
    if created.is_err() {
        let _ = fs::remove_file(&config_path);
    }
    created
}

async fn create_source(root: &Path, cancel: &CancellationToken) -> Result<(), Error> {
    let project = Workspace::open(root, cancel)
        .map_err(internal)?
        .configuration;
    project.source().init().await.map_err(|e| match e.kind() {
        StorageErrorKind::AlreadyExists => already_initialised(DEFAULT_SOURCE_PATH),
        _ => e.into(),
    })
}

fn already_initialised(name: &str) -> Error {
    Error::Config(format!(
        "already initialised: {name} exists, nothing was changed"
    ))
}

/// Writes a file that must not exist yet. A failed write leaves no file behind.
fn write_new(path: &Path, content: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(content.as_bytes()).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}

fn internal(err: impl std::fmt::Display) -> Error {
    Error::Internal(err.to_string())
}
