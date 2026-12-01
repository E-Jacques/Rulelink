//! A part of the project that a user named for scanning.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// A file or directory inside the project, relative to its root. Only [`Target::resolve`]
/// builds one, so a scan never reads outside the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub(crate) kind: Kind,
    pub(crate) path: PathBuf,
}

/// What a [`Target`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Read even if an ignore file, `exclude` or the hidden-file rule would skip it.
    File,
    /// Walked as the whole project is.
    Directory,
}

/// Why a path cannot be scanned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TargetError {
    /// Nothing is at the path.
    #[error("{} does not exist", .0.display())]
    NotFound(PathBuf),
    /// The path leads outside the project, through `..`, an absolute path or a link.
    #[error("{} leads outside the project", .0.display())]
    Outside(PathBuf),
    /// The path names something that is neither a file nor a directory, such as a pipe.
    #[error("{} is not a file or a directory", .0.display())]
    NotAFile(PathBuf),
    /// The path cannot name a file, for example a name too long or a loop of links.
    #[error("{} is not a valid path: {message}", .path.display())]
    Invalid {
        /// The path as given.
        path: PathBuf,
        /// Cause reported by the operating system.
        message: String,
    },
    /// The path or the project root exists but cannot be read.
    #[error("cannot read {}: {message}", .path.display())]
    Unreadable {
        /// The path at fault.
        path: PathBuf,
        /// Cause reported by the operating system.
        message: String,
    },
}

impl Target {
    /// What `raw`, relative to `root` or absolute, names inside the project at `root`.
    ///
    /// Both are resolved first, so `.`, `..` and symbolic links cannot lead out of the
    /// project unnoticed; a link inside the project names the file it leads to.
    ///
    /// # Errors
    /// [`TargetError`]: nothing at `raw`, outside the project, neither a file nor a
    /// directory, not a valid path, or unreadable.
    pub fn resolve(root: &Path, raw: &Path) -> Result<Self, TargetError> {
        let unreadable = |path: &Path, e: &std::io::Error| TargetError::Unreadable {
            path: path.to_path_buf(),
            message: e.to_string(),
        };
        let resolved = root.join(raw).canonicalize().map_err(|e| match e.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory => TargetError::NotFound(raw.into()),
            ErrorKind::PermissionDenied => unreadable(raw, &e),
            _ => TargetError::Invalid {
                path: raw.into(),
                message: e.to_string(),
            },
        })?;
        let canonical_root = root.canonicalize().map_err(|e| unreadable(root, &e))?;
        let path = resolved
            .strip_prefix(&canonical_root)
            .map_err(|_| TargetError::Outside(raw.into()))?
            .to_path_buf();
        let metadata = std::fs::metadata(&resolved).map_err(|e| unreadable(raw, &e))?;
        let kind = if metadata.is_dir() {
            Kind::Directory
        } else if written_as_directory(raw) {
            // Linux refuses `file.rs/`, macOS resolves it to the file: refuse it everywhere.
            return Err(TargetError::NotFound(raw.into()));
        } else if metadata.is_file() {
            Kind::File
        } else {
            return Err(TargetError::NotAFile(raw.into()));
        };
        Ok(Self { kind, path })
    }
}

/// Whether `raw` ends with a path separator, as only a directory is written.
fn written_as_directory(raw: &Path) -> bool {
    raw.to_string_lossy()
        .ends_with(|c: char| c == '/' || std::path::is_separator(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("dir");
        std::fs::create_dir_all(dir.path().join("src")).expect("mkdir");
        std::fs::write(dir.path().join("src").join("a.rs"), "").expect("write");
        dir
    }

    fn resolved(dir: &tempfile::TempDir, raw: &str) -> Result<(Kind, PathBuf), TargetError> {
        Target::resolve(dir.path(), Path::new(raw)).map(|t| (t.kind, t.path))
    }

    #[test]
    fn a_path_is_named_from_the_project_root_however_it_is_typed() {
        let dir = project();
        let file = (Kind::File, Path::new("src").join("a.rs"));
        let absolute = dir.path().join("src").join("a.rs");
        for raw in [
            "src/a.rs",
            "./src/../src/a.rs",
            absolute.to_str().expect("UTF-8"),
        ] {
            assert_eq!(resolved(&dir, raw), Ok(file.clone()), "{raw}");
        }
        assert_eq!(
            resolved(&dir, "src/"),
            Ok((Kind::Directory, PathBuf::from("src")))
        );
        assert_eq!(resolved(&dir, "."), Ok((Kind::Directory, PathBuf::new())));
    }

    #[test]
    fn a_missing_or_outside_path_is_refused_by_name() {
        let dir = project();
        let outside = tempfile::tempdir().expect("dir");
        let outside = outside.path().to_str().expect("UTF-8").to_owned();
        for (raw, why) in [
            ("src/b.rs", "src/b.rs does not exist".to_owned()),
            ("src/a.rs/", "src/a.rs/ does not exist".to_owned()),
            ("..", ".. leads outside the project".to_owned()),
            (
                "src/../..",
                "src/../.. leads outside the project".to_owned(),
            ),
            (&outside, format!("{outside} leads outside the project")),
        ] {
            let refused = resolved(&dir, raw).map_err(|e| e.to_string());
            assert_eq!(refused, Err(why), "{raw}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_names_what_it_leads_to_and_cannot_leave_the_project() {
        let dir = project();
        let outside = tempfile::tempdir().expect("dir");
        std::os::unix::fs::symlink(dir.path().join("src/a.rs"), dir.path().join("in.rs"))
            .expect("link");
        std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).expect("link");
        assert_eq!(
            resolved(&dir, "in.rs"),
            Ok((Kind::File, Path::new("src").join("a.rs")))
        );
        assert_eq!(
            resolved(&dir, "out"),
            Err(TargetError::Outside(PathBuf::from("out")))
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_is_refused_instead_of_read() {
        let dir = project();
        let made = std::process::Command::new("mkfifo")
            .arg(dir.path().join("pipe"))
            .status()
            .expect("mkfifo runs");
        assert!(made.success());
        assert_eq!(
            resolved(&dir, "pipe"),
            Err(TargetError::NotAFile(PathBuf::from("pipe")))
        );
    }
}
