//! The import Step the import Recipes share: reconcile candidate Rules with the Source, write
//! the new ones as `proposed`, and say what became of each.

use rulelink_adapter_sdk::{Change, RecipeContext, RecipeError, SameAs, Summary};
use rulelink_import::{Imported, Outcome, Proposals, Refused, SameStatement};
use rulelink_model::{AddError, RuleStatus};

/// Adds each proposal the Source does not know yet as a `proposed` Rule, under an Identifier
/// Rulelink allocates. The Source is written once, and only if a Rule was created.
pub(crate) async fn import(
    context: &RecipeContext,
    proposals: Proposals,
) -> Result<Vec<Outcome>, RecipeError> {
    let source = context.source.as_ref();
    let mut rule_set = source
        .read_ruleset()
        .await
        .map_err(RecipeError::Storage)?
        .rules;
    let outcomes =
        rulelink_import::import(&mut rule_set, &context.id_prefix, proposals).map_err(|err| {
            match err {
                AddError::IdentifierSpaceExhausted(_) => RecipeError::IdentifiersExhausted(err),
                // Proposals name no related Rule.
                AddError::UnknownRelated(_) => RecipeError::Internal(err.to_string()),
            }
        })?;
    if outcomes.iter().any(Outcome::is_created) {
        source
            .write_ruleset(&rule_set)
            .await
            .map_err(RecipeError::Storage)?;
    }
    Ok(outcomes)
}

/// What became of each proposal, then of each refused candidate, as data for the
/// application to show.
pub(crate) fn summary(outcomes: Vec<Outcome>, refused: Vec<Refused>) -> Summary {
    let not_imported = refused.into_iter().map(|r| Change::NotImported {
        proposal: r.label,
        title: r.title,
        reason: r.reason,
    });
    Summary {
        changes: outcomes
            .into_iter()
            .map(change)
            .chain(not_imported)
            .collect(),
    }
}

fn change(outcome: Outcome) -> Change {
    let Outcome {
        label,
        title,
        result,
    } = outcome;
    match result {
        Imported::Created(rule) => Change::Created {
            rule,
            status: RuleStatus::Proposed,
            title,
        },
        Imported::Skipped(same) => Change::Skipped {
            proposal: label,
            title,
            same_as: match same {
                SameStatement::Rule(id) => SameAs::Rule(id),
                SameStatement::Proposal { label, title } => SameAs::Proposal {
                    proposal: label,
                    title,
                },
            },
        },
    }
}
