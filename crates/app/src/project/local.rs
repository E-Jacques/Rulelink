//! A project that holds its own Rules and levels.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use rulelink_adapter_sdk::{ConfigMap, Destination, SourceStorage, StorageError, StoredRuleSet};
use rulelink_check::Levels;
use rulelink_config::{CheckLevels, RulesPrefix};
use rulelink_model::{RuleDraft, RuleId, RuleSet};

use super::Project;
use crate::Error;

/// The Rules are in the Source of the project, the prefix and the levels in `rulelink.toml`.
#[derive(Debug)]
pub(crate) struct LocalProject {
    pub(crate) source: Arc<dyn SourceStorage>,
    /// `source.path` as written, if the Source has one.
    pub(crate) source_path: Option<PathBuf>,
    pub(crate) settings: Arc<ConfigMap>,
}

#[async_trait]
impl Project for LocalProject {
    async fn read(&self) -> Result<StoredRuleSet, StorageError> {
        self.source.read_ruleset().await
    }

    async fn save(&self, changed: &RuleSet) -> Result<(), Error> {
        self.source.write_ruleset(changed).await?;
        Ok(())
    }

    async fn add(&self, draft: RuleDraft) -> Result<RuleId, Error> {
        let prefix = self.settings.get::<RulesPrefix>()?.prefix();
        let mut rules = self.read().await?.rules;
        let id = rules.add(prefix, draft)?;
        self.source.write_ruleset(&rules).await?;
        Ok(id)
    }

    fn levels(&self) -> Result<&Levels, Error> {
        Ok(self.settings.get::<CheckLevels>()?.levels())
    }

    fn destination(&self) -> Result<Destination, Error> {
        Ok(Destination::Source {
            storage: Arc::clone(&self.source),
            id_prefix: self.settings.get::<RulesPrefix>()?.prefix().clone(),
        })
    }

    fn label(&self) -> Result<&Path, Error> {
        self.source_path
            .as_deref()
            .ok_or_else(|| Error::Internal("the Source has no path to show".to_owned()))
    }

    fn local_source(&self) -> Result<&dyn SourceStorage, Error> {
        Ok(self.source.as_ref())
    }
}
