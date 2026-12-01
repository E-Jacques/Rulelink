//! Filesystem code scanning adapter: walks the project and indexes its Annotations.

mod error;
mod settings;
mod target;

use std::path::Path;

use ignore::WalkBuilder;
use ignore::overrides::{Override, OverrideBuilder};
use rulelink_link::LinkIndex;

pub use error::Error;
pub use settings::{ScanExclude, ScanFsConfig};
use target::Kind;
pub use target::{Target, TargetError};

/// Name of the Rulelink-specific ignore file, in `.gitignore` syntax.
const IGNORE_FILE: &str = ".rulelinkignore";
/// The byte that marks a file as binary.
const NUL: char = '\0';
/// Files above this size are skipped: they are data or generated code, not hand-written code.
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Scans the files under `root` for Annotations.
///
/// Honours `.gitignore`, `.ignore` and `.rulelinkignore` (also outside a Git repository),
/// plus `exclude`, a list of `.gitignore`-style patterns relative to `root`. Skips hidden
/// files, symbolic links, files over 2 MB, binary files and files that are not UTF-8.
///
/// # Errors
/// [`Error::InvalidExclude`] if the patterns cannot be combined (each one was checked when
/// parsed), [`Error::Unreadable`] for a directory or file that cannot be read.
pub fn scan(root: &Path, exclude: &ScanExclude) -> Result<LinkIndex, Error> {
    let mut index = LinkIndex::new();
    walk_into(root, root, exclude, &mut index)?;
    Ok(index)
}

/// Scans only `targets` for Annotations. A file of several targets is indexed once.
///
/// A named file is read whatever the exclusions; a binary file, a file that is not UTF-8
/// and a file over 2 MB are still skipped. Under a named directory, the files are exactly
/// those [`scan`] reads: an excluded or hidden directory gives none.
///
/// # Errors
/// As [`scan`].
pub fn scan_targets(
    root: &Path,
    exclude: &ScanExclude,
    targets: &[Target],
) -> Result<LinkIndex, Error> {
    let mut index = LinkIndex::new();
    for target in targets {
        let path = root.join(&target.path);
        match target.kind {
            Kind::File => index_file(root, &path, &mut index)?,
            Kind::Directory => walk_into(root, &path, exclude, &mut index)?,
        }
    }
    Ok(index)
}

/// Indexes the files under `start`, a directory of the project `root`, as [`scan`] selects
/// them.
///
/// The walk starts at `root` and enters only the directories on the way to `start`: a walk
/// started at `start` would never test `start` itself against the ignore files, `exclude`
/// or the hidden-file rule.
fn walk_into(
    root: &Path,
    start: &Path,
    exclude: &ScanExclude,
    index: &mut LinkIndex,
) -> Result<(), Error> {
    for entry in files_to_walk(root, start, exclude.patterns())? {
        let entry = entry.map_err(|e| Error::Unreadable {
            path: start.to_path_buf(),
            message: e.to_string(),
        })?;
        if entry.file_type().is_some_and(|t| t.is_file()) {
            index_file(root, entry.path(), index)?;
        }
    }
    Ok(())
}

/// The walk of `root` down to and under `start`: ignore files and `exclude` patterns
/// applied, nothing read yet.
fn files_to_walk(root: &Path, start: &Path, exclude: &[String]) -> Result<ignore::Walk, Error> {
    let overrides = overrides(root, exclude)
        .map_err(|(pattern, message)| Error::InvalidExclude { pattern, message })?;
    let start = start.to_path_buf();
    Ok(WalkBuilder::new(root)
        .require_git(false)
        .add_custom_ignore_filename(IGNORE_FILE)
        .overrides(overrides)
        .filter_entry(move |entry| {
            entry.path().starts_with(&start) || start.starts_with(entry.path())
        })
        .build())
}

/// Compiles `exclude`, as the walk applies it; parsing the settings does the same, so that
/// what it accepts can be scanned with.
///
/// On failure, returns the pattern at fault (all of them if they only fail together) and why.
fn overrides(root: &Path, exclude: &[String]) -> Result<Override, (String, String)> {
    let mut builder = OverrideBuilder::new(root);
    for pattern in exclude {
        // In an override, a leading `!` means "ignore".
        builder
            .add(&format!("!{pattern}"))
            .map_err(|e| (pattern.clone(), cause(&e)))?;
    }
    builder.build().map_err(|e| (exclude.join(", "), cause(&e)))
}

/// Why a pattern is refused, without the pattern as rewritten for the override.
fn cause(error: &ignore::Error) -> String {
    match error {
        ignore::Error::Glob { err, .. } => err.clone(),
        other => other.to_string(),
    }
}

/// Adds the Annotations of the file `path` of the project `root` to `index`, skipping what is
/// not hand-written text.
fn index_file(root: &Path, path: &Path, index: &mut LinkIndex) -> Result<(), Error> {
    let unreadable = |e: &dyn std::fmt::Display| Error::Unreadable {
        path: path.to_path_buf(),
        message: e.to_string(),
    };
    let metadata = std::fs::metadata(path).map_err(|e| unreadable(&e))?;
    // A pipe or a device could block a read forever.
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
        return Ok(());
    }
    let bytes = std::fs::read(path).map_err(|e| unreadable(&e))?;
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(());
    };
    // A NUL byte is valid UTF-8 but never in hand-written text: it marks a binary format
    // (image, archive, database) that happens to decode, the same heuristic `grep` uses.
    if !text.contains(NUL) {
        index.add_file(&relative(root, path), &text);
    }
    Ok(())
}

/// `path` relative to `root`, always `/`-separated.
///
/// Built from path components rather than the raw string, so a Windows path (`a\\b.rs`) comes out
/// as `a/b.rs` too: the same Location on every platform.
fn relative(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rulelink_model::RuleId;

    fn exclusions(patterns: &[&str]) -> ScanExclude {
        use rulelink_adapter_sdk::{Property, RawValue};
        let raw = patterns
            .iter()
            .map(|p| RawValue::String((*p).to_owned()))
            .collect();
        ScanExclude::parse(Some(&RawValue::Array(raw)))
            .unwrap_or_else(|e| panic!("{e}"))
            .value
    }

    fn cited(dir: &tempfile::TempDir, exclude: &[&str]) -> Vec<String> {
        scan(dir.path(), &exclusions(exclude))
            .unwrap_or_else(|e| panic!("{e}"))
            .locations(&RuleId("RULE-1".to_owned()))
            .into_iter()
            .map(|l| format!("{}:{}", l.path, l.line))
            .collect()
    }

    fn write(dir: &tempfile::TempDir, rel: &str, content: &[u8]) {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, content).expect("write");
    }

    #[test]
    fn skips_binary_non_utf8_and_oversized_files() {
        let dir = tempfile::tempdir().expect("dir");
        write(&dir, "ok.rs", b"// @rule RULE-1\n");
        write(&dir, "bin.dat", b"\0\0// @rule RULE-1\n");
        write(&dir, "latin.txt", b"// caf\xe9 @rule RULE-1\n");
        let mut big = b"// @rule RULE-1\n".to_vec();
        big.resize(usize::try_from(MAX_FILE_BYTES).expect("fits") + 1, b' ');
        write(&dir, "big.rs", &big);
        assert_eq!(cited(&dir, &[]), ["ok.rs:1"]);
    }

    #[test]
    fn nested_paths_use_forward_slashes_and_exclusions_apply() {
        let dir = tempfile::tempdir().expect("dir");
        write(&dir, "a/b/c.rs", b"// @rule RULE-1\n");
        write(&dir, "gen/x.rs", b"// @rule RULE-1\n");
        assert_eq!(cited(&dir, &["gen/"]), ["a/b/c.rs:1"]);
    }

    fn target(dir: &tempfile::TempDir, raw: &str) -> Target {
        Target::resolve(dir.path(), Path::new(raw)).unwrap_or_else(|e| panic!("{e}"))
    }

    fn cited_in(dir: &tempfile::TempDir, exclude: &[&str], targets: &[Target]) -> Vec<String> {
        scan_targets(dir.path(), &exclusions(exclude), targets)
            .unwrap_or_else(|e| panic!("{e}"))
            .locations(&RuleId("RULE-1".to_owned()))
            .into_iter()
            .map(|l| format!("{}:{}", l.path, l.line))
            .collect()
    }

    #[test]
    fn a_named_file_is_read_whatever_the_exclusions() {
        let dir = tempfile::tempdir().expect("dir");
        write(&dir, ".rulelinkignore", b"ignored.rs\n");
        write(&dir, "ignored.rs", b"// @rule RULE-1\n");
        write(&dir, "gen/x.rs", b"// @rule RULE-1\n");
        write(&dir, ".hidden.rs", b"// @rule RULE-1\n");
        write(&dir, "bin.dat", b"\0// @rule RULE-1\n");
        let named =
            ["ignored.rs", "gen/x.rs", ".hidden.rs", "bin.dat"].map(|file| target(&dir, file));
        assert_eq!(
            cited_in(&dir, &["gen/"], &named),
            [".hidden.rs:1", "gen/x.rs:1", "ignored.rs:1"]
        );
    }

    #[test]
    fn a_named_directory_is_walked_with_the_exclusions_of_the_project() {
        let dir = tempfile::tempdir().expect("dir");
        write(&dir, ".rulelinkignore", b"src/ignored.rs\n");
        write(&dir, "src/ok.rs", b"// @rule RULE-1\n");
        write(&dir, "src/ignored.rs", b"// @rule RULE-1\n");
        write(&dir, "src/gen/x.rs", b"// @rule RULE-1\n");
        write(&dir, "other.rs", b"// @rule RULE-1\n");
        let src = [target(&dir, "src")];
        assert_eq!(cited_in(&dir, &["src/gen/**"], &src), ["src/ok.rs:1"]);
    }

    #[test]
    fn a_named_directory_that_is_excluded_or_hidden_gives_nothing() {
        let dir = tempfile::tempdir().expect("dir");
        write(&dir, ".rulelinkignore", b"build/\n");
        for file in ["gen/x.rs", "build/y.rs", ".github/z.yml", "gen/sub/w.rs"] {
            write(&dir, file, b"# @rule RULE-1\n");
        }
        for named in ["gen", "gen/sub", "build", ".github"] {
            let found = cited_in(&dir, &["gen/"], &[target(&dir, named)]);
            assert_eq!(found, Vec::<String>::new(), "{named}");
        }
    }

    #[test]
    fn a_file_named_twice_is_indexed_once() {
        let dir = tempfile::tempdir().expect("dir");
        write(&dir, "src/a.rs", b"// @rule RULE-1\n");
        let targets = [target(&dir, "src"), target(&dir, "src/a.rs")];
        assert_eq!(cited_in(&dir, &[], &targets), ["src/a.rs:1"]);
    }
}
