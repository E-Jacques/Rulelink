//! Recipe use case: run a Recipe by its identifier, from its settings to its result.
//! See `docs/architecture/11-recipes.md`.

mod asker;
mod runner;

use rulelink_adapter_sdk::{
    ConfigResult, Preparation, RawTable, Recipe, RecipeContext, WithWarnings,
};
use rulelink_recipes::{FileImport, JiraImport, JiraTicketImport};

pub use asker::{Asker, Reply, yes_no};
pub use rulelink_adapter_sdk::{
    Answer, Change, Choice, Question, QuestionId, QuestionKind, SameAs, Summary,
};

use asker::PresetAnswers;

use crate::{ConfigError, Error, InputError, Workspace};

/// `R::create`, for the list of Recipes (Factory).
fn create<R: Recipe + 'static>(
    settings: RawTable,
    context: &RecipeContext,
) -> ConfigResult<Box<dyn Recipe>> {
    let created = R::create(settings, context)?;
    Ok(WithWarnings {
        value: Box::new(created.value),
        warnings: created.warnings,
    })
}

/// A Recipe built into this version.
struct RecipeEntry {
    id: &'static str,
    create: fn(RawTable, &RecipeContext) -> ConfigResult<Box<dyn Recipe>>,
}

/// The Recipes built into this version.
const RECIPES: &[RecipeEntry] = &[
    RecipeEntry {
        id: FileImport::ID,
        create: create::<FileImport>,
    },
    RecipeEntry {
        id: JiraImport::ID,
        create: create::<JiraImport>,
    },
    RecipeEntry {
        id: JiraTicketImport::ID,
        create: create::<JiraTicketImport>,
    },
];

/// The identifier of every Recipe built into this version.
pub(crate) fn identifiers() -> Vec<&'static str> {
    RECIPES.iter().map(|entry| entry.id).collect()
}

/// Runs the Recipe named `id` against `project` until it is done, answering its Questions
/// from `answers` (`<id>=<value>`, as `--answer` gives them) first, then through `asker`.
/// Returns what the Recipe says it did.
///
/// # Errors
/// [`Error::Input`] for an unknown Recipe, a malformed `--answer` or one the Recipe refuses;
/// [`Error::Config`] for invalid Recipe settings; [`Error::Remote`] when the Recipe needs
/// authentication or an outside service fails; [`Error::Interrupted`] when the person stops
/// the run. What earlier Steps wrote stays written.
pub async fn exec(
    project: &Workspace,
    id: &str,
    answers: &[String],
    asker: &mut dyn Asker,
) -> Result<Summary, Error> {
    let entry = find(id)?;
    let mut preset = PresetAnswers::parse(answers, asker)?;
    let recipe = prepared(project, entry, &mut preset).await?;
    let summary = runner::run(recipe.as_ref(), &mut preset, project.cancel()).await?;
    // Only a run that reached its end has asked every Question it was going to ask.
    warn_unused(&mut preset, entry.id)?;
    Ok(summary)
}

fn find(id: &str) -> Result<&'static RecipeEntry, Error> {
    RECIPES.iter().find(|entry| entry.id == id).ok_or_else(|| {
        InputError::UnknownRecipe {
            id: id.to_owned(),
            known: RECIPES.iter().map(|entry| entry.id).collect(),
        }
        .into()
    })
}

/// The Recipe, created from its settings and ready to run.
async fn prepared(
    project: &Workspace,
    entry: &RecipeEntry,
    asker: &mut dyn Asker,
) -> Result<Box<dyn Recipe>, Error> {
    let settings = project.recipe_settings(entry.id)?;
    let created = (entry.create)(settings, &project.recipe_context()?).map_err(|cause| {
        ConfigError::Recipe {
            id: entry.id,
            cause,
        }
    })?;
    for warning in &created.warnings {
        asker.warn(&format!("[recipe.{}]: {warning}", entry.id))?;
    }
    let recipe = created.value;
    match recipe.prepare().await? {
        Preparation::Ready => Ok(recipe),
        Preparation::NeedsAuthentication(message) => Err(Error::Remote(message)),
        // A way to prepare added to the contract that this version cannot carry out.
        other => Err(Error::Internal(format!(
            "Recipe {} needs a preparation this version does not support: {other:?}",
            entry.id
        ))),
    }
}

/// Warns about each `--answer` whose identifier no Question used.
fn warn_unused(preset: &mut PresetAnswers<'_>, recipe: &str) -> Result<(), Error> {
    let asked: Vec<&str> = preset.asked().iter().map(QuestionId::as_str).collect();
    let asked = if asked.is_empty() {
        "no Question".to_owned()
    } else {
        asked.join(", ")
    };
    let unused: Vec<String> = preset
        .unused()
        .map(|id| {
            format!("--answer {id}: no Question of {recipe} has this identifier; it asked: {asked}")
        })
        .collect();
    unused.iter().try_for_each(|message| preset.warn(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_identifiers_are_plain_toml_keys_in_service_action_form() {
        for entry in RECIPES {
            let valid = entry.id.split('-').count() >= 2
                && entry.id.split('-').all(|part| {
                    !part.is_empty()
                        && part
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                });
            assert!(valid, "{}", entry.id);
        }
    }
}
