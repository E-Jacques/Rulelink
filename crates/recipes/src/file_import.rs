//! `file-import`: imports the proposals of a proposals file.

use std::path::Path;

use async_trait::async_trait;
use rulelink_adapter_sdk::{
    ConfigResult, History, Next, Preparation, Question, QuestionId, QuestionKind, RawTable, Recipe,
    RecipeContext, RecipeError, Step, TableParser, WithWarnings,
};

use crate::import::{import, summary};

/// The identifier of the only Question.
const PATH: &str = "path";

/// Imports a proposals file as `proposed` Rules, skipping known statements. One Question,
/// `path`; no settings.
#[derive(Debug)]
pub struct FileImport {
    context: RecipeContext,
}

impl FileImport {
    /// The identifier of the Recipe.
    pub const ID: &'static str = "file-import";

    fn path_question() -> Question {
        Question {
            id: PATH.into(),
            text: "Path of the proposals file, relative to the project root (at most 2 MiB)"
                .to_owned(),
            kind: QuestionKind::Text,
        }
    }
}

#[async_trait]
impl Recipe for FileImport {
    fn create(settings: RawTable, context: &RecipeContext) -> ConfigResult<Self> {
        let WithWarnings { warnings, .. } = TableParser::new(settings).finish()?;
        Ok(WithWarnings {
            value: Self {
                context: context.clone(),
            },
            warnings,
        })
    }

    fn id(&self) -> &'static str {
        Self::ID
    }

    fn description(&self) -> &'static str {
        "Imports the proposals of a proposals file as proposed Rules, skipping known statements."
    }

    async fn prepare(&self) -> Result<Preparation, RecipeError> {
        Ok(Preparation::Ready)
    }

    async fn next(&self, history: &History) -> Result<Next, RecipeError> {
        let id = QuestionId::from(PATH);
        let Some(answer) = history.answer(&id) else {
            return Ok(Step::Ask(Self::path_question()).into());
        };
        let reject = |reason: String| {
            Ok(Step::Reject {
                question: QuestionId::from(PATH),
                reason,
            }
            .into())
        };
        let Some(path) = answer.text() else {
            return Err(RecipeError::Internal(format!(
                "the core gave {answer:?} to the text Question {PATH}"
            )));
        };
        if path.trim().is_empty() {
            return reject("give the path of a proposals file".to_owned());
        }
        // A file the person named but that cannot be imported is refused, so that a typed
        // path is asked again; a disk failure is not theirs.
        let proposals =
            match rulelink_import::read_file(&self.context.project_root, Path::new(path)) {
                Ok(proposals) => proposals,
                Err(err) if err.kind.is_input() => return reject(err.to_string()),
                Err(err) => return Err(RecipeError::Internal(err.to_string())),
            };
        let outcomes = import(&self.context, proposals).await?;
        Ok(Step::Done(summary(outcomes, Vec::new())).into())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rulelink_adapter_json::JsonAdapter;
    use rulelink_adapter_sdk::{
        AdapterContext, Answer, Change, Entry, Event, RawValue, RuleWriter, StorageAdapter, Summary,
    };

    use super::*;

    async fn recipe(dir: &Path) -> FileImport {
        let adapter_context = AdapterContext {
            project_root: dir.to_path_buf(),
            cancel: rulelink_adapter_sdk::CancellationToken::default(),
        };
        let settings = RawTable::new(
            "source",
            [("path".to_owned(), RawValue::String("rules.json".to_owned()))].into(),
        );
        let source = JsonAdapter::create(settings, &adapter_context)
            .unwrap_or_else(|e| panic!("{e}"))
            .value;
        source.init().await.unwrap_or_else(|e| panic!("{e}"));
        let context = RecipeContext {
            project_root: dir.to_path_buf(),
            cancel: rulelink_adapter_sdk::CancellationToken::default(),
            destination: rulelink_adapter_sdk::Destination::Source {
                storage: Arc::new(source),
                id_prefix: rulelink_model::IdPrefix::default(),
            },
        };
        FileImport::create(
            RawTable::new("recipe.file-import", std::collections::BTreeMap::new()),
            &context,
        )
        .unwrap_or_else(|e| panic!("{e}"))
        .value
    }

    fn answered(path: &str) -> History {
        let mut history = History::default();
        history.push(Entry {
            event: Event::Asked {
                question: FileImport::path_question(),
                answer: Answer::Text(path.to_owned()),
            },
            memo: None,
        });
        history
    }

    #[tokio::test]
    async fn with_no_history_it_asks_for_the_path() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let next = recipe(dir.path()).await.next(&History::default()).await;
        assert!(matches!(next, Ok(Next { step: Step::Ask(q), .. }) if q.id.as_str() == PATH));
    }

    #[tokio::test]
    async fn with_the_path_answered_it_imports_and_is_done() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            dir.path().join("p.json"),
            r#"{"proposals": [{"title": "T", "statement": "S"}]}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let recipe = recipe(dir.path()).await;
        let next = recipe.next(&answered("p.json")).await;
        let expected = Summary {
            changes: vec![Change::Created {
                rule: rulelink_model::RuleId::parse("RULE-001", "id")
                    .unwrap_or_else(|e| panic!("{e}")),
                status: rulelink_model::RuleStatus::Proposed,
                title: "T".to_owned(),
            }],
        };
        assert!(
            matches!(&next, Ok(Next { step: Step::Done(s), .. }) if *s == expected),
            "{next:?}"
        );
    }

    #[tokio::test]
    async fn blank_or_unimportable_paths_are_refused_so_they_can_be_asked_again() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let recipe = recipe(dir.path()).await;
        for (path, reason) in [
            (" ", "give the path of a proposals file"),
            (
                "missing.json",
                "missing.json was not imported, nothing was changed: the file was not found",
            ),
        ] {
            let next = recipe.next(&answered(path)).await;
            assert!(
                matches!(
                    &next,
                    Ok(Next { step: Step::Reject { question, reason: given }, .. })
                        if question.as_str() == PATH && given == reason
                ),
                "{next:?}"
            );
        }
    }
}
