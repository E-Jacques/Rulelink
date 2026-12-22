//! The environment variables of the process, read once at the edge and passed down, so that
//! a test can give others without changing those of the process.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// The variables. No `Debug`: some hold secrets.
pub(crate) struct Environment(Vec<(OsString, OsString)>);

impl Environment {
    /// The variables of the process, as they are now.
    pub(crate) fn read() -> Self {
        Self(std::env::vars_os().collect())
    }

    /// The value of `name`, if it is set.
    fn value(&self, name: &str) -> Option<&OsStr> {
        self.0
            .iter()
            .find(|(key, _)| {
                // Windows does not tell `Path` from `PATH`.
                if cfg!(windows) {
                    key.eq_ignore_ascii_case(name)
                } else {
                    key == name
                }
            })
            .map(|(_, value)| value.as_os_str())
    }

    /// The value of `name` as it is written, if it is set and is Unicode.
    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        self.value(name)?.to_str()
    }

    /// The trimmed value of `name`, if it is set and not blank.
    pub(crate) fn filled(&self, name: &str) -> Option<&str> {
        self.text(name)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }

    /// The value of `name`, if it is an absolute path.
    pub(crate) fn absolute(&self, name: &str) -> Option<PathBuf> {
        self.value(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    }
}

#[cfg(test)]
impl Environment {
    /// An environment with only `variables`.
    pub(crate) fn of(variables: &[(&str, &str)]) -> Self {
        Self(
            variables
                .iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_variable_is_not_filled() {
        let environment = Environment::of(&[("A", " a "), ("B", " \n")]);
        assert_eq!(environment.filled("A"), Some("a"));
        assert_eq!(environment.text("A"), Some(" a "));
        assert_eq!(environment.filled("B"), None);
        assert_eq!(environment.filled("C"), None);
    }

    #[test]
    fn a_relative_folder_is_ignored() {
        let environment = Environment::of(&[("HOME", "somewhere")]);
        assert_eq!(environment.absolute("HOME"), None);
    }
}
