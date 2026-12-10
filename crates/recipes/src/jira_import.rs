//! `jira-import`: imports the Rules written in the Jira issues a JQL query returns.

use async_trait::async_trait;
use rulelink_adapter_sdk::{
    ConfigResult, History, Next, Preparation, Question, QuestionId, QuestionKind, RawTable, Recipe,
    RecipeContext, RecipeError, Step, WithWarnings,
};
use rulelink_import::Proposals;

use crate::import::{import, summary};
use crate::jira::{self, JiraSource, jira_settings};

jira_settings!("recipe.jira-import");

/// The identifier of the only Question.
const JQL: &str = "jql";

/// Imports the Rules written in the issues a JQL query returns as `proposed` Rules, skipping
/// known statements. One Question, `jql`; settings `url`, `edition`, `pattern`.
#[derive(Debug)]
pub struct JiraImport {
    context: RecipeContext,
    jira: JiraSource,
}

impl JiraImport {
    /// The identifier of the Recipe.
    pub const ID: &'static str = "jira-import";

    fn jql_question() -> Question {
        Question {
            id: JQL.into(),
            text: "JQL query selecting the issues to read".to_owned(),
            kind: QuestionKind::Text,
        }
    }
}

#[async_trait]
impl Recipe for JiraImport {
    fn create(table: RawTable, context: &RecipeContext) -> ConfigResult<Self> {
        let WithWarnings {
            value: (jira, _),
            warnings,
        } = settings(table)?;
        Ok(WithWarnings {
            value: Self {
                context: context.clone(),
                jira,
            },
            warnings,
        })
    }

    fn id(&self) -> &'static str {
        Self::ID
    }

    fn description(&self) -> &'static str {
        "Imports the Rules written in the Jira issues a JQL query returns as proposed Rules, \
         skipping known statements. Reads Jira only."
    }

    async fn prepare(&self) -> Result<Preparation, RecipeError> {
        self.jira.prepare().await
    }

    async fn next(&self, history: &History) -> Result<Next, RecipeError> {
        let Some(answer) = history.answer(&QuestionId::from(JQL)) else {
            return Ok(Step::Ask(Self::jql_question()).into());
        };
        let reject = |reason: String| {
            Ok(Step::Reject {
                question: QuestionId::from(JQL),
                reason,
            }
            .into())
        };
        let Some(jql) = answer.text() else {
            return Err(RecipeError::Internal(format!(
                "the core gave {answer:?} to the text Question {JQL}"
            )));
        };
        if jql.trim().is_empty() {
            return reject("give a JQL query".to_owned());
        }
        let issues = match self.jira.client()?.search(jql).await {
            Ok(issues) => issues,
            Err(err) => {
                return match jira::refused_request(&err) {
                    Some(reason) => reject(reason),
                    None => Err(jira::service(&err)),
                };
            }
        };
        let (candidates, mut refused) = self.jira.candidates(&issues);
        let (proposals, invalid) = Proposals::from_candidates(candidates);
        refused.extend(invalid);
        let outcomes = import(&self.context, proposals).await?;
        Ok(Step::Done(summary(outcomes, refused)).into())
    }
}
