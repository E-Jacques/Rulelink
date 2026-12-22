//! The port the use cases read and write a project's Rules and levels through, whichever side
//! holds them: the project itself ([`LocalProject`]) or a Remote ([`RemoteProject`]).
//!
//! [`Workspace::open`](crate::Workspace::open) picks the side; nothing after it does. See
//! `docs/architecture/02-sources-of-truth.md`, section 5.9.

mod local;
mod remote;

use std::path::Path;

use async_trait::async_trait;
use rulelink_adapter_sdk::{Destination, SourceStorage, StorageError, StoredRuleSet};
use rulelink_check::Levels;
use rulelink_model::{RuleDraft, RuleId, RuleSet};

pub(crate) use local::LocalProject;
pub(crate) use remote::RemoteProject;

use crate::checks::Checked;
use crate::{ConfigError, Error};

/// Where the Rules and levels of an open project are, and where its results go.
///
/// A method with a default is something only one side does. A new one gets a default only if
/// that default is right for the side that does not override it.
#[async_trait]
pub(crate) trait Project: std::fmt::Debug + Send + Sync {
    /// The Rules, and whether they are stored in Canonical form. A Remote's are those it held
    /// when the project was opened: they do not show what [`save`](Self::save) or
    /// [`add`](Self::add) wrote since, so a use case reads first, then writes once.
    ///
    /// # Errors
    /// [`StorageError`], kept whole: to `check` and `doctor`, a Source of the wrong shape is
    /// not a failure.
    async fn read(&self) -> Result<StoredRuleSet, StorageError>;

    /// Saves `changed`: the Rules [`read`](Self::read) gave, with transitions or edits
    /// applied. New Rules go through [`add`](Self::add).
    async fn save(&self, changed: &RuleSet) -> Result<(), Error>;

    /// Creates `draft` as a `proposed` Rule and returns the Identifier it was given.
    async fn add(&self, draft: RuleDraft) -> Result<RuleId, Error>;

    /// The level of each Finding.
    fn levels(&self) -> Result<&Levels, Error>;

    /// Where a Recipe puts the Rules it finds.
    fn destination(&self) -> Result<Destination, Error>;

    /// What output names the Rules by: the rules file as `rulelink.toml` writes it, or the
    /// Remote and its project.
    fn label(&self) -> Result<&Path, Error>;

    /// Sends the result of a check to whoever collects them. Returns whether someone does.
    async fn report(&self, _checked: &Checked) -> Result<bool, Error> {
        Ok(false)
    }

    /// The Source in the project, for what only a rules file can do: be created, and be
    /// rewritten in Canonical form.
    ///
    /// # Errors
    /// [`ConfigError::NoRulesFile`] when there is none.
    fn local_source(&self) -> Result<&dyn SourceStorage, Error> {
        Err(ConfigError::NoRulesFile.into())
    }

    /// Whether a Remote holds the Rules. For wording only: a difference in behaviour is a
    /// method of this trait.
    fn is_remote(&self) -> bool {
        false
    }
}
