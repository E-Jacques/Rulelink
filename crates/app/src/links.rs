//! Link use cases: where the code cites a Rule.

use std::path::{Path, PathBuf};

use rulelink_adapter_scan_fs::Target;
use rulelink_link::{Cited, Location};
use rulelink_model::{RuleId, Standing};

use crate::{Error, Workspace};

/// An Identifier of the Source and the places that cite it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// How the Identifier stands in the Source: its Rule, or retired without one.
    pub standing: Standing,
    /// The Annotations that cite it, sorted by path then line.
    pub locations: Vec<Location>,
}

/// Finds the code locations that cite `id`.
///
/// Scans only if the Source knows the Identifier, as one Rule or as a Retired identifier, so
/// an unknown or shared one fails before any file is read.
///
/// # Errors
/// [`Error::Input`] if the Source does not know `id`, [`Error::Config`] if the exclusion
/// patterns cannot be combined, [`Error::Source`] for a missing, invalid or unsupported
/// Source or one where several Rules have `id`, [`Error::Internal`] if a file cannot be read.
pub async fn locate(project: &Workspace, id: &RuleId) -> Result<Located, Error> {
    let rule_set = crate::rules::read_source(project).await?;
    let standing = rule_set
        .standing(id)
        .map_err(|shared| crate::rules::in_rules_file(project, &shared))?
        .ok_or_else(|| Error::Input(format!("{id} is not a Rule of this project")))?;
    let index = rulelink_adapter_scan_fs::scan(project.root(), project.scan_exclude()?)?;
    Ok(Located {
        standing,
        locations: index.locations(id),
    })
}

/// The Rules that the code under `paths` cites, in Identifier order, each with the places
/// under `paths` that cite it.
///
/// A path is relative to the project root, or absolute. A file is read even if the scan
/// skips it elsewhere; a directory is walked as for `check`. Every path is checked before the
/// Source is read.
///
/// # Errors
/// [`Error::Input`] for a path that does not exist or leads outside the project,
/// [`Error::Config`] if the exclusion patterns cannot be combined, [`Error::Source`] for a
/// missing, invalid or unsupported Source or one where several Rules have a cited
/// Identifier, [`Error::Internal`] if the project or a file cannot be read.
pub async fn context(project: &Workspace, paths: &[String]) -> Result<Vec<Cited>, Error> {
    let targets = paths
        .iter()
        .map(|path| target(project.root(), path))
        .collect::<Result<Vec<_>, _>>()?;
    let rule_set = crate::rules::read_source(project).await?;
    let index =
        rulelink_adapter_scan_fs::scan_targets(project.root(), project.scan_exclude()?, &targets)?;
    rulelink_link::cited_rules(&rule_set, &index)
        .map_err(|shared| crate::rules::in_rules_file(project, &shared))
}

/// What `raw`, a path the user typed, names inside the project at `root`.
///
/// Both are resolved first, so `..`, `.` and symbolic links cannot lead out of the project
/// unnoticed.
fn target(root: &Path, raw: &str) -> Result<Target, Error> {
    let resolved = root.join(raw).canonicalize().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::Input(format!("{raw} does not exist")),
        _ => Error::Internal(format!("cannot read {raw}: {e}")),
    })?;
    let root = root
        .canonicalize()
        .map_err(|e| Error::Internal(format!("cannot read the project root: {e}")))?;
    let inside: PathBuf = resolved
        .strip_prefix(&root)
        .map_err(|_| Error::Input(format!("{raw} leads outside the project")))?
        .to_path_buf();
    Ok(if resolved.is_dir() {
        Target::Directory(inside)
    } else {
        Target::File(inside)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(dir.path().join("src")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(dir.path().join("src").join("a.rs"), "").unwrap_or_else(|e| panic!("{e}"));
        dir
    }

    #[test]
    fn a_path_is_named_from_the_project_root_however_it_is_typed() {
        let dir = project();
        let file = Target::File(Path::new("src").join("a.rs"));
        for raw in ["src/a.rs", "./src/../src/a.rs"] {
            assert_eq!(target(dir.path(), raw).ok(), Some(file.clone()), "{raw}");
        }
        assert_eq!(
            target(dir.path(), "src/").ok(),
            Some(Target::Directory(PathBuf::from("src")))
        );
        assert_eq!(
            target(dir.path(), ".").ok(),
            Some(Target::Directory(PathBuf::new()))
        );
    }

    #[test]
    fn a_missing_or_outside_path_is_refused_by_name() {
        let dir = project();
        for (raw, why) in [
            ("src/b.rs", "src/b.rs does not exist"),
            ("..", ".. leads outside the project"),
            ("src/../..", "src/../.. leads outside the project"),
        ] {
            match target(dir.path(), raw) {
                Err(Error::Input(message)) => assert_eq!(message, why),
                other => panic!("{raw}: {other:?}"),
            }
        }
    }
}
