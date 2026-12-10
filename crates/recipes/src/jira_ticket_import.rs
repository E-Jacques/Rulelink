//! `jira-ticket-import`: imports the Rules written in Jira issues chosen in a sprint of a
//! board.

use async_trait::async_trait;
use external_services::jira_api::{Issue, Sprint, SprintState};
use rulelink_adapter_sdk::{
    Answer, Choice, ConfigError, ConfigResult, History, Memo, Next, Preparation, Problem, Property,
    Question, QuestionId, QuestionKind, RawTable, RawValue, Recipe, RecipeContext, RecipeError,
    Step, Summary, WithWarnings,
};
use rulelink_import::Proposals;
use serde::{Deserialize, Serialize};

use crate::import::{import, summary};
use crate::jira::{self, JiraSource, jira_settings};

jira_settings!("recipe.jira-ticket-import", Board);

/// `board`: the number of the Scrum board whose sprints are offered.
#[derive(Debug)]
pub(crate) struct Board(u64);

impl Property for Board {
    const KEY: &'static str = "recipe.jira-ticket-import.board";

    fn parse(raw: Option<&RawValue>) -> ConfigResult<Self> {
        let refuse = |message: String| ConfigError::new(Problem::new(Self::KEY, message));
        match raw {
            Some(RawValue::Integer(board)) if *board > 0 => {
                Ok(WithWarnings::new(Self(board.unsigned_abs())))
            }
            Some(RawValue::Integer(_) | RawValue::LargeInteger(_)) => Err(refuse(format!(
                "`{}` must be the number of a board, from 1",
                Self::KEY
            ))),
            Some(other) => Err(refuse(format!(
                "`{}` must be the number of a board, found {}",
                Self::KEY,
                other.kind_name()
            ))),
            None => Err(refuse(format!("missing `{}`", Self::KEY))),
        }
    }
}

/// The identifiers of the Questions.
const SPRINT: &str = "sprint";
const ISSUE: &str = "issue";

/// A sprint as kept in the memo of the `sprint` Question.
#[derive(Serialize, Deserialize)]
struct KeptSprint {
    id: String,
    name: String,
}

/// An issue as kept in the memo of the `issue` Question, so that it is read once per run.
#[derive(Serialize, Deserialize)]
struct KeptIssue {
    key: String,
    summary: String,
    url: String,
    description: String,
}

impl From<Issue> for KeptIssue {
    fn from(issue: Issue) -> Self {
        Self {
            key: issue.key,
            summary: issue.summary,
            url: issue.url,
            description: issue.description,
        }
    }
}

impl From<&KeptIssue> for Issue {
    fn from(kept: &KeptIssue) -> Self {
        Self {
            key: kept.key.clone(),
            summary: kept.summary.clone(),
            url: kept.url.clone(),
            description: kept.description.clone(),
        }
    }
}

/// Imports the Rules written in issues chosen in a sprint of a board as `proposed` Rules,
/// skipping known statements. Questions `sprint` (one) and `issue` (several); settings
/// `url`, `board`, `edition`, `pattern`.
#[derive(Debug)]
pub struct JiraTicketImport {
    context: RecipeContext,
    jira: JiraSource,
    board: u64,
}

impl JiraTicketImport {
    /// The identifier of the Recipe.
    pub const ID: &'static str = "jira-ticket-import";

    /// Asks the sprint, keeping the sprints offered in the memo.
    async fn ask_sprint(&self) -> Result<Next, RecipeError> {
        let sprints = self
            .jira
            .client()?
            .sprints(self.board)
            .await
            .map_err(|err| RecipeError::Service(format!("board {}: {err}", self.board)))?;
        if sprints.is_empty() {
            return Ok(nothing(&format!("Board {} has no sprint", self.board)));
        }
        let options = sprints.iter().map(sprint_option).collect();
        let kept: Vec<KeptSprint> = sprints
            .into_iter()
            .map(|sprint| KeptSprint {
                id: sprint.id.to_string(),
                name: sprint.name,
            })
            .collect();
        let text = format!("Sprint of board {}", self.board);
        ask(SPRINT, text, options, false, &kept)
    }

    /// Asks the issues of `sprint`, keeping them, descriptions included, in the memo.
    async fn ask_issues(&self, sprint: &KeptSprint) -> Result<Next, RecipeError> {
        let id = sprint.id.parse::<u64>().map_err(|err| {
            RecipeError::Internal(format!("sprint {} kept in the memo: {err}", sprint.id))
        })?;
        let issues = self
            .jira
            .client()?
            .sprint_issues(id)
            .await
            .map_err(|err| jira::service(&err))?;
        if issues.is_empty() {
            return Ok(nothing(&format!("{} has no issue", sprint.name)));
        }
        let options = issues
            .iter()
            .map(|issue| Choice {
                id: issue.key.clone(),
                label: format!("{}: {}", issue.key, issue.summary),
            })
            .collect();
        let kept: Vec<KeptIssue> = issues.into_iter().map(KeptIssue::from).collect();
        let text = format!("Issues of {} to read", sprint.name);
        ask(ISSUE, text, options, true, &kept)
    }

    /// The sprint answered, among those offered; or why it is refused.
    fn chosen_sprint(
        &self,
        answer: &Answer,
        memo: Option<&Memo>,
    ) -> Result<Result<KeptSprint, String>, RecipeError> {
        let sprints: Vec<KeptSprint> = kept(memo)?;
        let offered: Vec<String> = sprints.iter().map(|s| s.id.clone()).collect();
        let chosen = answer
            .single()
            .and_then(|chosen| sprints.into_iter().find(|sprint| sprint.id == chosen));
        Ok(chosen.ok_or_else(|| {
            format!(
                "choose one sprint of board {} by its number: {}",
                self.board,
                offered.join(", ")
            )
        }))
    }
}

#[async_trait]
impl Recipe for JiraTicketImport {
    fn create(table: RawTable, context: &RecipeContext) -> ConfigResult<Self> {
        let WithWarnings {
            value: (jira, map),
            warnings,
        } = settings(table)?;
        let board = jira::read::<Board>(&map)?.0;
        Ok(WithWarnings {
            value: Self {
                context: context.clone(),
                jira,
                board,
            },
            warnings,
        })
    }

    fn id(&self) -> &'static str {
        Self::ID
    }

    fn description(&self) -> &'static str {
        "Imports the Rules written in Jira issues chosen in a sprint of a board as proposed \
         Rules, skipping known statements. Reads Jira only."
    }

    async fn prepare(&self) -> Result<Preparation, RecipeError> {
        self.jira.prepare().await
    }

    async fn next(&self, history: &History) -> Result<Next, RecipeError> {
        let sprint_id = QuestionId::from(SPRINT);
        let Some(answer) = history.answer(&sprint_id) else {
            return self.ask_sprint().await;
        };
        let sprint = match self.chosen_sprint(answer, history.memo(&sprint_id))? {
            Ok(sprint) => sprint,
            Err(reason) => return Ok(reject(SPRINT, reason)),
        };
        let issue_id = QuestionId::from(ISSUE);
        let Some(answer) = history.answer(&issue_id) else {
            return self.ask_issues(&sprint).await;
        };
        let issues: Vec<KeptIssue> = kept(history.memo(&issue_id))?;
        let chosen = match chosen_issues(answer, &issues, &sprint) {
            Ok(chosen) => chosen,
            Err(reason) => return Ok(reject(ISSUE, reason)),
        };
        let (candidates, mut refused) = self.jira.candidates(&chosen);
        let (proposals, invalid) = Proposals::from_candidates(candidates);
        refused.extend(invalid);
        let outcomes = import(&self.context, proposals).await?;
        Ok(Step::Done(summary(&outcomes, &refused)).into())
    }
}

/// The issues answered, each one of those offered; or why the Answer is refused.
fn chosen_issues(
    answer: &Answer,
    issues: &[KeptIssue],
    sprint: &KeptSprint,
) -> Result<Vec<Issue>, String> {
    if answer.values().is_empty() {
        return Err("choose at least one issue".to_owned());
    }
    answer
        .values()
        .iter()
        .map(|key| {
            issues
                .iter()
                .find(|issue| issue.key == *key)
                .map(Issue::from)
                .ok_or_else(|| {
                    let offered: Vec<&str> = issues.iter().map(|i| i.key.as_str()).collect();
                    format!(
                        "{key} is not an issue of {}; choose among: {}",
                        sprint.name,
                        offered.join(", ")
                    )
                })
        })
        .collect()
}

/// `Sprint 41 (active)`.
fn sprint_option(sprint: &Sprint) -> Choice {
    let state = match &sprint.state {
        SprintState::Active => "active",
        SprintState::Future => "future",
        SprintState::Closed => "closed",
        SprintState::Other(other) => other.as_str(),
    };
    Choice {
        id: sprint.id.to_string(),
        label: format!("{} ({state})", sprint.name),
    }
}

/// Asks a choice among `options`, keeping `memo`.
fn ask<T: Serialize>(
    id: &str,
    text: String,
    options: Vec<Choice>,
    multiple: bool,
    memo: &T,
) -> Result<Next, RecipeError> {
    let question = Question {
        id: id.into(),
        text,
        kind: QuestionKind::Choice { options, multiple },
    };
    Ok(Next {
        step: Step::Ask(question),
        memo: Some(keep(memo)?),
    })
}

/// The run ends with nothing to choose from.
fn nothing(why: &str) -> Next {
    Step::Done(Summary(vec![
        format!("{why}: nothing to import"),
        "0 created, 0 skipped".to_owned(),
    ]))
    .into()
}

fn reject(question: &str, reason: String) -> Next {
    Step::Reject {
        question: QuestionId::from(question),
        reason,
    }
    .into()
}

fn keep<T: Serialize>(value: &T) -> Result<Memo, RecipeError> {
    serde_json::to_string(value)
        .map(Memo)
        .map_err(|err| RecipeError::Internal(format!("the memo cannot be written: {err}")))
}

/// What the memo kept. The core keeps it with the Question it was given with, so a
/// missing or unreadable one is a bug.
fn kept<T: for<'de> Deserialize<'de>>(memo: Option<&Memo>) -> Result<T, RecipeError> {
    let memo = memo.ok_or_else(|| RecipeError::Internal("the memo was not kept".to_owned()))?;
    serde_json::from_str(&memo.0)
        .map_err(|err| RecipeError::Internal(format!("the memo cannot be read: {err}")))
}
