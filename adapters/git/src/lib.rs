//! Git adapter: what Git knows about the working tree of a project, read with the `git`
//! command.

mod error;

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

pub use error::Error;

/// Where the working tree of a project stands against its last commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkingTree {
    /// The SHA of the last commit, or `None` outside a Git repository or before the first
    /// commit.
    pub commit: Option<String>,
    /// The files, relative to the project root and `/`-separated, that differ from the last
    /// commit or are not in it (ignored files left out). Empty outside a Git repository.
    pub changed: BTreeSet<String>,
}

impl WorkingTree {
    /// Whether one of `files` (relative to the project root, `/`-separated) is not committed.
    /// Outside a Git repository nothing is committed, so any file counts.
    ///
    /// ```
    /// use rulelink_adapter_git::WorkingTree;
    ///
    /// let tree = WorkingTree { commit: Some("abc".into()), changed: ["src/a.rs".into()].into() };
    /// assert!(tree.any_uncommitted(["src/a.rs", "src/b.rs"]));
    /// assert!(!tree.any_uncommitted(["src/b.rs"]));
    /// ```
    pub fn any_uncommitted<'a>(&self, files: impl IntoIterator<Item = &'a str>) -> bool {
        let mut files = files.into_iter();
        match self.commit {
            Some(_) => files.any(|file| self.changed.contains(file)),
            None => files.next().is_some(),
        }
    }
}

/// Reads the state of the working tree under `root` with the `git` command. Git missing, or
/// `root` outside a repository, gives no commit and no change.
#[must_use]
pub fn working_tree(root: &Path) -> WorkingTree {
    let Some(commit) = git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]) else {
        return WorkingTree {
            commit: None,
            changed: BTreeSet::new(),
        };
    };
    let mut changed = BTreeSet::new();
    let listings = [
        git(root, &["diff", "--name-only", "--relative", "-z", "HEAD"]),
        git(root, &["ls-files", "--others", "--exclude-standard", "-z"]),
    ];
    for listing in listings.into_iter().flatten() {
        changed.extend(
            listing
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_owned),
        );
    }
    WorkingTree {
        commit: Some(commit.trim().to_owned()),
        changed,
    }
}

/// The standard output of `git <args>` run in `root`, if it succeeds.
fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_a_repository_there_is_no_commit_and_every_file_is_uncommitted() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let tree = working_tree(dir.path());
        assert_eq!(tree.commit, None);
        assert!(tree.any_uncommitted(["a.rs"]));
        assert!(!tree.any_uncommitted(std::iter::empty()));
    }
}
