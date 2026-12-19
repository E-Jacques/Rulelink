//! The import Step the import Recipes share: reconcile candidate Rules with the Source, write
//! the new ones as `proposed`, and say what became of each.

use rulelink_adapter_sdk::{
    Candidate, CandidateReceiver, Change, Destination, ReceivedAs, RecipeContext, RecipeError,
    SameAs, SourceStorage, Summary,
};
use rulelink_import::{Imported, Outcome, Proposals, Refused, SameStatement};
use rulelink_model::{AddError, IdPrefix, RuleStatus};

/// Adds each proposal not known yet as a `proposed` Rule: to the Source, under an Identifier
/// Rulelink allocates, or through the Remote, which allocates it and skips the duplicates.
pub(crate) async fn import(
    context: &RecipeContext,
    proposals: Proposals,
) -> Result<Vec<Outcome>, RecipeError> {
    match &context.destination {
        Destination::Source { storage, id_prefix } => {
            into_source(storage.as_ref(), id_prefix, proposals).await
        }
        Destination::Receiver(receiver) => through(receiver.as_ref(), proposals).await,
    }
}

/// Sends every proposal to `receiver` and reads back what became of each.
async fn through(
    receiver: &dyn CandidateReceiver,
    proposals: Proposals,
) -> Result<Vec<Outcome>, RecipeError> {
    let candidates = proposals
        .into_labelled()
        .into_iter()
        .map(|(label, draft)| Candidate { label, draft })
        .collect();
    let answers = receiver.receive(candidates).await?;
    Ok(answers
        .into_iter()
        .map(|r| Outcome {
            label: r.label,
            title: r.title,
            result: match r.outcome {
                ReceivedAs::Created(id) => Imported::Created(id),
                ReceivedAs::DuplicateOf(id) => Imported::Skipped(SameStatement::Rule(id)),
            },
        })
        .collect())
}

/// The Source is written once, and only if a Rule was created.
async fn into_source(
    source: &dyn SourceStorage,
    id_prefix: &IdPrefix,
    proposals: Proposals,
) -> Result<Vec<Outcome>, RecipeError> {
    let mut rule_set = source
        .read_ruleset()
        .await
        .map_err(RecipeError::Storage)?
        .rules;
    let outcomes = rulelink_import::import(&mut rule_set, id_prefix, proposals).map_err(|err| {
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
