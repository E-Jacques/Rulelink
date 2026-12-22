//! A project whose Rules and levels a Remote holds.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use rulelink_adapter_remote::{Remote, Snapshot};
use rulelink_adapter_sdk::{Destination, StorageError, StoredRuleSet};
use rulelink_check::Levels;
use rulelink_model::{RuleDraft, RuleId, RuleSet};

use super::Project;
use crate::Error;
use crate::checks::Checked;

/// The state read from the Remote when the project was opened, and the Remote to write
/// through.
#[derive(Debug)]
pub(crate) struct RemoteProject {
    remote: Arc<Remote>,
    snapshot: Snapshot,
    label: PathBuf,
    /// The directory whose Git state goes with a result.
    root: PathBuf,
}

impl RemoteProject {
    /// The project in `root`, whose `remote` gave `snapshot`.
    pub(crate) fn new(root: &Path, remote: Remote, snapshot: Snapshot) -> Self {
        let settings = remote.settings();
        let label = PathBuf::from(format!("{} {}", settings.url, settings.project_path()));
        Self {
            remote: Arc::new(remote),
            snapshot,
            label,
            root: root.to_path_buf(),
        }
    }
}

#[async_trait]
impl Project for RemoteProject {
    async fn read(&self) -> Result<StoredRuleSet, StorageError> {
        Ok(StoredRuleSet {
            rules: self.snapshot.rules.clone(),
            // There is no file whose layout could be off.
            canonical: true,
        })
    }

    async fn save(&self, changed: &RuleSet) -> Result<(), Error> {
        for rule in changed.changed_since(&self.snapshot.rules) {
            self.remote.replace_rule(rule).await?;
        }
        Ok(())
    }

    async fn add(&self, draft: RuleDraft) -> Result<RuleId, Error> {
        self.snapshot.rules.admits(&draft)?;
        Ok(self.remote.create_rule(draft).await?.id)
    }

    fn levels(&self) -> Result<&Levels, Error> {
        Ok(&self.snapshot.levels)
    }

    fn destination(&self) -> Result<Destination, Error> {
        Ok(Destination::Receiver(Arc::clone(&self.remote) as _))
    }

    fn label(&self) -> Result<&Path, Error> {
        Ok(&self.label)
    }

    /// Sends the report with the last commit and whether a scanned file is not committed.
    async fn report(&self, checked: &Checked) -> Result<bool, Error> {
        let tree = rulelink_adapter_git::working_tree(&self.root);
        let uncommitted = tree.any_uncommitted(checked.scanned());
        self.remote
            .send_result(&checked.report_v1(), tree.commit.as_deref(), uncommitted)
            .await?;
        Ok(true)
    }

    fn is_remote(&self) -> bool {
        true
    }
}
