//! The user's cache and configuration folders, read from the environment the way each
//! system defines them, so that a test can point them elsewhere.

use std::path::PathBuf;

use crate::environment::Environment;

/// Where the user's caches go: `%LOCALAPPDATA%` on Windows, `~/Library/Caches` on macOS,
/// `$XDG_CACHE_HOME` or `~/.cache` elsewhere.
pub(crate) fn cache(environment: &Environment) -> Option<PathBuf> {
    if cfg!(windows) {
        environment.absolute("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        environment
            .absolute("HOME")
            .map(|home| home.join("Library").join("Caches"))
    } else {
        environment
            .absolute("XDG_CACHE_HOME")
            .or_else(|| environment.absolute("HOME").map(|home| home.join(".cache")))
    }
}

/// Where the user's settings go: `%APPDATA%` on Windows, `~/Library/Application Support` on
/// macOS, `$XDG_CONFIG_HOME` or `~/.config` elsewhere.
pub(crate) fn config(environment: &Environment) -> Option<PathBuf> {
    if cfg!(windows) {
        environment.absolute("APPDATA")
    } else if cfg!(target_os = "macos") {
        environment
            .absolute("HOME")
            .map(|home| home.join("Library").join("Application Support"))
    } else {
        environment.absolute("XDG_CONFIG_HOME").or_else(|| {
            environment
                .absolute("HOME")
                .map(|home| home.join(".config"))
        })
    }
}

/// Replaces `path` with `content`: a temporary file in the same folder, renamed over it, so
/// that a failure leaves the previous file whole. On Unix, only the user can read it.
pub(crate) fn replace_private(path: &std::path::Path, content: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let tmp = path.with_file_name(name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let written = options
        .open(&tmp)
        .and_then(|mut file| file.write_all(content.as_bytes()))
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}
