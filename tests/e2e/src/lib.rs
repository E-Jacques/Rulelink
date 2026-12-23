//! Harness for end-to-end tests: runs the real `rulelink` binary against a fixture
//! repository in a temporary directory.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Result of one `rulelink` invocation.
#[derive(Debug)]
pub struct Run {
    /// Process exit code.
    pub code: i32,
    /// Captured standard output.
    pub stdout: String,
    /// Captured standard error.
    pub stderr: String,
}

/// A throwaway repository on disk.
#[derive(Debug)]
pub struct Repo {
    dir: tempfile::TempDir,
}

impl Default for Repo {
    fn default() -> Self {
        Self::new()
    }
}

impl Repo {
    /// Creates an empty repository directory.
    ///
    /// # Panics
    /// Panics if the temporary directory cannot be created.
    #[must_use]
    pub fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("temp dir"),
        }
    }

    /// Root of the repository.
    #[must_use]
    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Writes a file (creating parent directories).
    ///
    /// # Panics
    /// Panics on I/O failure.
    pub fn write(&self, rel: &str, content: &str) {
        let path = self.path().join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, content).expect("write");
    }

    /// Reads a file, or `None` if it does not exist.
    #[must_use]
    pub fn read(&self, rel: &str) -> Option<String> {
        fs::read_to_string(self.path().join(rel)).ok()
    }

    /// Runs `rulelink <args>` in the repository root.
    ///
    /// # Panics
    /// Panics if the binary cannot be built or started.
    #[must_use]
    pub fn run(&self, args: &[&str]) -> Run {
        self.run_with(args, &[])
    }

    /// Runs `rulelink <args>` in the repository root with the environment variables `env`
    /// set. The Jira and Remote credentials of the machine running the tests are never passed on.
    ///
    /// # Panics
    /// Panics if the binary cannot be built or started.
    #[must_use]
    pub fn run_with(&self, args: &[&str], env: &[(&str, &str)]) -> Run {
        self.run_with_input(args, env, "")
    }

    /// As [`Repo::run_with`], with `input` written to standard input, as a person would
    /// type it.
    ///
    /// # Panics
    /// Panics if the binary cannot be built or started.
    #[must_use]
    pub fn run_with_input(&self, args: &[&str], env: &[(&str, &str)], input: &str) -> Run {
        use std::io::Write as _;
        let mut child = Command::new(rulelink_bin())
            .args(args)
            .current_dir(self.path())
            .env_remove("RULELINK_JIRA_EMAIL")
            .env_remove("RULELINK_JIRA_TOKEN")
            .env_remove("RULELINK_TOKEN")
            .env_remove("RULELINK_TOKEN_URL")
            .env_remove("RULELINK_SESSION_STORE")
            .env_remove("RULELINK_ID_TOKEN")
            .env_remove("ACTIONS_ID_TOKEN_REQUEST_URL")
            .env_remove("ACTIONS_ID_TOKEN_REQUEST_TOKEN")
            .envs(env.iter().copied())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("binary runs");
        if let Some(mut stdin) = child.stdin.take() {
            // The command may stop before reading everything.
            let _ = stdin.write_all(input.as_bytes());
        }
        let output = child.wait_with_output().expect("binary runs");
        Run {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

/// `schema`, a published JSON Schema, refusing in addition every field it does not declare.
/// A report schema lets a later version add fields; the current version must not print any
/// by accident.
#[must_use]
pub fn closed(mut schema: serde_json::Value) -> serde_json::Value {
    fn close(node: &mut serde_json::Value) {
        match node {
            serde_json::Value::Object(map) => {
                if map.contains_key("properties") {
                    map.insert(
                        "additionalProperties".into(),
                        serde_json::Value::Bool(false),
                    );
                }
                map.values_mut().for_each(close);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(close),
            _ => {}
        }
    }
    close(&mut schema);
    schema
}

/// Builds (once) and locates the `rulelink` binary.
///
/// # Panics
/// Panics if the build fails.
#[must_use]
pub fn rulelink_bin() -> PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let status = Command::new(cargo)
            .args(["build", "--quiet", "-p", "rulelink-cli"])
            .current_dir(&root)
            .status()
            .expect("cargo runs");
        assert!(status.success(), "building rulelink-cli failed");
        let target =
            std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
        target
            .join("debug")
            .join(format!("rulelink{}", std::env::consts::EXE_SUFFIX))
    })
    .clone()
}
