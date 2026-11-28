//! The settings of a JSON Source: `[source]`, apart from `kind`.

use std::path::Path;

use rulelink_adapter_sdk::{
    ConfigError, ConfigResult, Problem, ProjectPath, Property, RawValue, WithWarnings,
    required_text,
};

/// `source.path`: the JSON file holding the Rules, inside the project. Required.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourcePath(ProjectPath);

impl SourcePath {
    /// The path, relative to the project root.
    pub(crate) fn as_path(&self) -> &Path {
        self.0.as_path()
    }
}

impl Property for SourcePath {
    const KEY: &'static str = "source.path";

    fn parse(raw: Option<&RawValue>) -> ConfigResult<Self> {
        let text = required_text(Self::KEY, raw)?;
        let path = ProjectPath::parse(text).map_err(|why| {
            let message = format!("`{}` \"{}\" {why}", Self::KEY, text.escape_debug());
            ConfigError::new(Problem::new(Self::KEY, message))
        })?;
        Ok(WithWarnings::new(Self(path)))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rulelink_adapter_sdk::{AdapterContext, RawTable, StorageAdapter};

    use super::*;
    use crate::JsonAdapter;

    fn create(entries: BTreeMap<String, RawValue>) -> ConfigResult<JsonAdapter> {
        let context = AdapterContext {
            project_root: "project".into(),
            cancel: rulelink_adapter_sdk::CancellationToken::default(),
        };
        JsonAdapter::create(RawTable::new("source", entries), &context)
    }

    fn source(path: &str) -> BTreeMap<String, RawValue> {
        let path = RawValue::String(path.to_owned());
        BTreeMap::from([("path".to_owned(), path)])
    }

    #[test]
    fn an_adapter_is_created_before_its_file_exists() {
        assert!(create(source("a.json")).is_ok());
    }

    #[test]
    fn an_unknown_setting_is_refused() {
        let mut settings = source("a.json");
        settings.insert("pth".to_owned(), RawValue::Boolean(true));
        let error = create(settings).expect_err("refused");
        assert!(error.to_string().contains("source.pth"), "{error}");
    }

    #[test]
    fn a_path_leaving_the_project_is_refused_by_name() {
        let error = create(source("../x.json")).expect_err("refused");
        assert_eq!(
            error.to_string(),
            "`source.path` \"../x.json\" must be a relative path inside the project, without `..`"
        );
    }

    #[test]
    fn the_path_is_required() {
        let error = create(BTreeMap::new()).expect_err("refused");
        assert_eq!(error.to_string(), "missing `source.path`");
    }
}
