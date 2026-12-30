//! Rule use cases: create a Rule and move it along its lifecycle.

use std::path::PathBuf;

use rulelink_model::{
    LifecycleError, Rule, RuleDraft, RuleEdit, RuleId, RuleSet, RuleStatus, SearchText,
};

use crate::{Error, Workspace, WriteOutcome};

/// The Rules of the Source the project points to, or those read from its Remote.
///
/// # Errors
/// [`Error::Source`] for a missing, invalid or unsupported Source.
pub async fn read_source(project: &Workspace) -> Result<RuleSet, Error> {
    Ok(project.port().read().await?.rules)
}

/// Reads the Rules, applies `change`, then saves them once.
///
/// Any failure of `change` leaves the Rules as they were.
async fn update_source<T>(
    project: &Workspace,
    change: impl FnOnce(&mut RuleSet) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut rule_set = read_source(project).await?;
    let out = change(&mut rule_set)?;
    project.port().save(&rule_set).await?;
    Ok(out)
}

/// Appends `draft` to the Source as a `proposed` Rule and returns its new Identifier. On a
/// Remote, the Remote gives the Identifier.
///
/// # Errors
/// [`Error::Input`] if a related Rule does not exist, [`Error::Source`] for a missing,
/// invalid or unsupported Source, one that cannot be written, or if no Identifier is left;
/// [`Error::Remote`] if the Remote refuses the Rule or cannot be reached.
pub async fn add(project: &Workspace, draft: RuleDraft) -> Result<RuleId, Error> {
    project.port().add(draft).await
}

/// The Rules that contain `text` (any, if `None`) and are in `status` (any, if `None`), in
/// Identifier order. Reads the Source; never writes it.
///
/// # Errors
/// [`Error::Source`] for a missing, invalid or unsupported Source.
pub async fn select(
    project: &Workspace,
    text: Option<&SearchText>,
    status: Option<RuleStatus>,
) -> Result<Vec<Rule>, Error> {
    let rule_set = read_source(project).await?;
    Ok(rule_set.select(text, status).into_iter().cloned().collect())
}

/// Rewrites the Source into Canonical form, leaving it untouched if it already is.
///
/// # Errors
/// [`Error::Source`] for a missing, invalid or unsupported Source (which is left as it was),
/// or one that cannot be written.
pub async fn format(project: &Workspace) -> Result<Formatted, Error> {
    let source = project.port().local_source()?;
    let path = project.source_path()?.to_path_buf();
    let rule_set = source.read_ruleset().await?.rules;
    let outcome = source.write_ruleset(&rule_set).await?;
    Ok(Formatted { path, outcome })
}

/// Result of [`format`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatted {
    /// The Source, as `rulelink.toml` names it (relative to the project root).
    pub path: PathBuf,
    /// Whether the file had to change.
    pub outcome: WriteOutcome,
}

/// Classifies a refused transition.
fn refused(project: &Workspace, refusal: LifecycleError) -> Error {
    Error::transition(refusal, project.source_path())
}

/// Moves a `proposed` Rule to `validated`.
///
/// # Errors
/// [`Error::Input`] if the Rule does not exist or is not `proposed`, [`Error::Source`] if
/// several Rules have the Identifier; otherwise as [`add`].
pub async fn approve(project: &Workspace, id: &RuleId) -> Result<(), Error> {
    update_source(project, |set| {
        set.approve(id).map_err(|e| refused(project, e))
    })
    .await
}

/// Moves a `proposed` Rule to `rejected`, which retires its Identifier.
///
/// # Errors
/// [`Error::Input`] if the Rule does not exist or is not `proposed`, [`Error::Source`] if
/// several Rules have the Identifier; otherwise as [`add`].
pub async fn reject(project: &Workspace, id: &RuleId) -> Result<(), Error> {
    update_source(project, |set| {
        set.reject(id).map_err(|e| refused(project, e))
    })
    .await
}

/// Moves a `validated` Rule to `obsolete`, which retires its Identifier, and records the Rule that
/// replaces it, if any.
///
/// # Errors
/// [`Error::Input`] if the Rule does not exist or is not `validated`, or the replacement is
/// unknown or the Rule itself, [`Error::Source`] if several Rules have the Identifier;
/// otherwise as [`add`].
pub async fn obsolete(
    project: &Workspace,
    id: &RuleId,
    superseded_by: Option<&RuleId>,
) -> Result<(), Error> {
    update_source(project, |set| {
        set.obsolete(id, superseded_by)
            .map_err(|e| refused(project, e))
    })
    .await
}

/// Replaces the fields `edit` gives on the `proposed` Rule `id`; the others and the
/// Identifier stay. Returns whether the Rule changed; the Source is written only then.
///
/// # Errors
/// [`Error::Input`] if the Rule does not exist or is not `proposed`, or a related Rule is
/// unknown or the Rule itself, [`Error::Source`] if several Rules have the Identifier;
/// otherwise as [`add`].
pub async fn edit(project: &Workspace, id: &RuleId, edit: RuleEdit) -> Result<bool, Error> {
    let mut rule_set = read_source(project).await?;
    let changed = rule_set
        .edit(id, edit)
        .map_err(|e| Error::edit(e, project.source_path()))?;
    // Nothing to save: a hand-formatted Source keeps its layout.
    if changed {
        project.port().save(&rule_set).await?;
    }
    Ok(changed)
}
