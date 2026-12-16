//! JSON file adapter: the Rule set in one file, written in Canonical form.
//!
//! Its methods do blocking file access: nothing else has to run meanwhile in the command line.

mod error;
mod settings;
mod shape;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use rulelink_adapter_sdk::{
    AdapterContext, ConfigResult, RawTable, RuleReader, RuleWriter, StorageAdapter, StorageError,
    StorageErrorKind, StoredRuleSet, TableParser, WithWarnings, WriteOutcome,
};
use rulelink_model::{Rule, RuleId, RuleSet};

use settings::SourcePath;

/// The published JSON Schema of the file, `schemas/rules.schema.json`.
const SCHEMA_URL: &str =
    "https://raw.githubusercontent.com/E-Jacques/Rulelink/main/schemas/rules.schema.json";

/// The Storage adapter of a JSON file. Its only setting is `path`, the file, inside the
/// project.
///
/// ```
/// use std::collections::BTreeMap;
///
/// use rulelink_adapter_json::JsonAdapter;
/// use rulelink_adapter_sdk::{AdapterContext, RawTable, RawValue, StorageAdapter};
///
/// let path = RawValue::String("rules/rules.json".to_owned());
/// let settings = RawTable::new("source", BTreeMap::from([("path".to_owned(), path)]));
/// let context = AdapterContext {
///     project_root: ".".into(),
///     cancel: Default::default(),
/// };
/// // Nothing is read: the file does not have to exist yet.
/// let adapter = JsonAdapter::create(settings, &context)?.value;
/// # Ok::<(), rulelink_adapter_sdk::ConfigError>(())
/// ```
#[derive(Debug)]
pub struct JsonAdapter {
    path: PathBuf,
}

impl JsonAdapter {
    /// The value of `source.kind` that selects this adapter.
    pub const KIND: &'static str = "json";
}

impl StorageAdapter for JsonAdapter {
    fn create(settings: RawTable, context: &AdapterContext) -> ConfigResult<Self> {
        let parsed = TableParser::new(settings)
            .property::<SourcePath>()
            .finish()?;
        // The property was just declared: it is in the map.
        let path = parsed
            .value
            .get::<SourcePath>()
            .map_err(|e| {
                use rulelink_adapter_sdk::{ConfigError, Problem};
                ConfigError::new(Problem::new(e.key, e.to_string()))
            })?
            .as_path();
        Ok(WithWarnings {
            value: Self {
                path: context.project_root.join(path),
            },
            warnings: parsed.warnings,
        })
    }
}

#[async_trait]
impl RuleReader for JsonAdapter {
    async fn read_ruleset(&self) -> Result<StoredRuleSet, StorageError> {
        let text = fs::read_to_string(&self.path).map_err(|e| error::from_read(&self.path, &e))?;
        let rules = shape::parse(&self.path, &text)?;
        Ok(StoredRuleSet {
            canonical: rules.is_canonical(&text),
            rules,
        })
    }

    async fn read_rule(&self, id: &RuleId) -> Result<Option<Rule>, StorageError> {
        let rules = self.read_ruleset().await?.rules;
        let found = rules
            .find(id)
            .map_err(|shared| error::invalid(&self.path, shared))?;
        Ok(found.cloned())
    }
}

#[async_trait]
impl RuleWriter for JsonAdapter {
    /// Parent directories are created. The file names its JSON Schema, for editors.
    async fn init(&self) -> Result<(), StorageError> {
        let rules = RuleSet {
            schema: Some(SCHEMA_URL.into()),
            ..RuleSet::empty()
        };
        create_file(&self.path, &rules.to_canonical())
    }

    async fn write_ruleset(&self, rules: &RuleSet) -> Result<WriteOutcome, StorageError> {
        // Content that cannot be read as a Rule set is reported, never replaced: the caller
        // may not have read it first. A missing file has nothing to lose.
        match self.read_ruleset().await {
            // The file is in canonical form and would be written as it already is.
            Ok(stored)
                if stored.canonical && stored.rules.to_canonical() == rules.to_canonical() =>
            {
                return Ok(WriteOutcome::Unchanged);
            }
            Ok(_) => {}
            Err(error) if *error.kind() == StorageErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        replace_file(&self.path, &rules.to_canonical())
            .map_err(|e| error::write_failed(&self.path, &e))?;
        Ok(WriteOutcome::Changed)
    }

    async fn write_rule(&self, rule: &Rule) -> Result<WriteOutcome, StorageError> {
        let mut rules = self.read_ruleset().await?.rules;
        rules
            .put(rule.clone())
            .map_err(|e| error::from_put(&self.path, e))?;
        self.write_ruleset(&rules).await
    }
}

/// Reads `text` as the content of a rules file, as this adapter reads its file, for anything
/// else that holds Rules in this format, such as a Remote. `location` names it in errors.
///
/// ```
/// let rules = rulelink_adapter_json::parse_rules("state".as_ref(), r#"{"format": 1}"#)?;
/// assert!(rules.rules.is_empty());
/// # Ok::<(), rulelink_adapter_sdk::StorageError>(())
/// ```
///
/// # Errors
/// [`StorageErrorKind::Invalid`] for text that is not JSON or of another format,
/// [`StorageErrorKind::WrongShape`] for JSON that is not a Rule set.
pub fn parse_rules(location: &Path, text: &str) -> Result<RuleSet, StorageError> {
    shape::parse(location, text)
}

/// Writes `content` to a file that must not exist yet. A failure leaves no file behind.
fn create_file(path: &Path, content: &str) -> Result<(), StorageError> {
    let failed = |e: io::Error| error::write_failed(path, &e);
    create_parent_directories(path).map_err(failed)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => error::already_exists(path),
            _ => failed(e),
        })?;
    file.write_all(content.as_bytes()).map_err(|e| {
        let _ = fs::remove_file(path);
        failed(e)
    })
}

/// Replaces the file with `content`, creating it and its directories if they are missing.
///
/// The content goes to a temporary file in the same directory, which then replaces the
/// target, so a failure leaves the previous file intact.
fn replace_file(path: &Path, content: &str) -> io::Result<()> {
    create_parent_directories(path)?;
    let tmp = temporary_sibling(path);
    let result = File::create(&tmp)
        .and_then(|mut file| {
            file.write_all(content.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn create_parent_directories(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)
}

fn temporary_sibling(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}

#[cfg(test)]
mod tests;
