//! The import Step the import Recipes share: reconcile candidate Rules with the Source, write
//! the new ones as `proposed`, and say what became of each.

use rulelink_adapter_sdk::{RecipeContext, RecipeError, Summary};
use rulelink_import::{Imported, Outcome, Proposals, SameStatement};
use rulelink_model::AddError;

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

/// One line per proposal, then the totals: `Created RULE-004 (proposed): Title`,
/// `Skipped proposal 2 (Title): same statement as RULE-001`, `1 created, 1 skipped`.
pub(crate) fn summary(outcomes: &[Outcome]) -> Summary {
    let mut lines: Vec<String> = outcomes.iter().map(line).collect();
    let created = outcomes.iter().filter(|o| o.is_created()).count();
    let skipped = outcomes.len() - created;
    lines.push(format!("{created} created, {skipped} skipped"));
    Summary(lines)
}

fn line(outcome: &Outcome) -> String {
    let Outcome {
        number,
        title,
        result,
    } = outcome;
    match result {
        Imported::Created(id) => format!("Created {id} (proposed): {title}"),
        Imported::Skipped(same) => {
            let known = match same {
                SameStatement::Rule(id) => id.to_string(),
                SameStatement::Proposal(first) => format!("proposal {first}"),
            };
            format!("Skipped proposal {number} ({title}): same statement as {known}")
        }
    }
}
