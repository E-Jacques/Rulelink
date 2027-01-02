//! `jira-ticket-import`: imports the Rules written in Jira issues chosen in a sprint of a
//! board.

use async_trait::async_trait;
use rulelink_adapter_sdk::{
    Answer, Choice, ConfigError, ConfigResult, Event, History, Memo, Next, Preparation, Problem,
    Property, Question, QuestionId, QuestionKind, RawTable, RawValue, Recipe, RecipeContext,
    RecipeError, Step, Summary, WithWarnings,
};
use rulelink_external_services::jira_api::{Issue, JiraError, Sprint, SprintState};
use serde::{Deserialize, Serialize};

use crate::jira::{self, JiraSource, jira_settings};

jira_settings!("recipe.jira-ticket-import", Board);

/// The memo of the warning that the board has no sprint: the run ends at the next Step.
const NO_SPRINT: &str = "no-sprint";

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
    id: u64,
    name: String,
}

/// What the memo of the `issue` Question keeps, so that the issues are read once per run:
/// the sprint they belong to, and each issue with its text.
#[derive(Serialize, Deserialize)]
struct KeptIssues {
    sprint: u64,
    issues: Vec<KeptIssue>,
}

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
        let sprints = match self.jira.client()?.sprints(self.board).await {
            Ok(sprints) => sprints,
            // An unknown board (404) or one without sprints (400) is a wrong `board`.
            Err(
                err @ JiraError::Rejected {
                    status: 400 | 404, ..
                },
            ) => {
                return Err(RecipeError::Input(
                    format!("`{}` = {}: {err}", Board::KEY, self.board).into(),
                ));
            }
            Err(err) => return Err(jira::service(&err)),
        };
        if sprints.is_empty() {
            return Ok(Next {
                step: Step::Warn(format!(
                    "Board {} has no sprint: nothing to import",
                    self.board
                )),
                memo: Some(Memo(NO_SPRINT.to_owned())),
            });
        }
        let options = sprints.iter().map(sprint_option).collect();
        let kept: Vec<KeptSprint> = sprints
            .into_iter()
            .map(|sprint| KeptSprint {
                id: sprint.id,
                name: sprint.name,
            })
            .collect();
        let text = format!("Sprint of board {}", self.board);
        ask(SPRINT, text, options, false, &kept)
    }

    /// Asks the issues of `sprint`, keeping them, descriptions included, in the memo. A
    /// sprint with no issue is refused, so that another one is chosen.
    async fn ask_issues(&self, sprint: &KeptSprint) -> Result<Next, RecipeError> {
        let issues = self
            .jira
            .client()?
            .sprint_issues(sprint.id)
            .await
            .map_err(|err| jira::service(&err))?;
        if issues.is_empty() {
            return Ok(reject(
                SPRINT,
                format!("{} has no issue; choose another sprint", sprint.name),
            ));
        }
        let options = issues
            .iter()
            .map(|issue| Choice {
                id: issue.key.clone(),
                label: format!("{}: {}", issue.key, issue.summary),
            })
            .collect();
        let kept = KeptIssues {
            sprint: sprint.id,
            issues: issues.into_iter().map(KeptIssue::from).collect(),
        };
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
        let offered: Vec<String> = sprints.iter().map(|s| s.id.to_string()).collect();
        let refused = |given: &str| {
            format!(
                "{given} is not a sprint of board {}; choose one by its number: {}",
                self.board,
                offered.join(", ")
            )
        };
        let given = match chosen(answer)? {
            [one] => one,
            several => return Ok(Err(format!("choose one sprint, not {}", several.len()))),
        };
        let chosen = sprints
            .into_iter()
            .find(|sprint| sprint.id.to_string() == *given);
        Ok(chosen.ok_or_else(|| refused(&quoted(given))))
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
            if warned_no_sprint(history) {
                return Ok(Step::Done(Summary::default()).into());
            }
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
        let kept: KeptIssues = kept(history.memo(&issue_id))?;
        // Issues listed for another sprint, had the sprint been chosen again.
        if kept.sprint != sprint.id {
            return self.ask_issues(&sprint).await;
        }
        let chosen = match chosen_issues(chosen(answer)?, &kept.issues, &sprint) {
            Ok(chosen) => chosen,
            Err(reason) => return Ok(reject(ISSUE, reason)),
        };
        Ok(self.jira.import(&self.context, &chosen).await?.into())
    }
}

/// Whether the last Step warned that the board has no sprint.
fn warned_no_sprint(history: &History) -> bool {
    history.entries().last().is_some_and(|entry| {
        matches!(entry.event, Event::Warned(_))
            && entry.memo.as_ref().is_some_and(|memo| memo.0 == NO_SPRINT)
    })
}

/// The option identifiers of an Answer to a choice Question.
fn chosen(answer: &Answer) -> Result<&[String], RecipeError> {
    answer.chosen().ok_or_else(|| {
        RecipeError::Internal(format!("the core gave {answer:?} to a choice Question"))
    })
}

/// The issues answered, each one of those offered and each once, in the order given; or
/// why the Answer is refused.
fn chosen_issues(
    given: &[String],
    issues: &[KeptIssue],
    sprint: &KeptSprint,
) -> Result<Vec<Issue>, String> {
    if given.is_empty() {
        return Err("choose at least one issue".to_owned());
    }
    let mut chosen: Vec<Issue> = Vec::new();
    for given in given {
        if chosen.iter().any(|issue| issue.key == *given) {
            continue;
        }
        let Some(issue) = issues.iter().find(|issue| issue.key == *given) else {
            let offered: Vec<&str> = issues.iter().map(|i| i.key.as_str()).collect();
            return Err(format!(
                "{} is not an issue of {}; choose among: {}",
                quoted(given),
                sprint.name,
                offered.join(", ")
            ));
        };
        chosen.push(issue.into());
    }
    Ok(chosen)
}

/// A value as given, escaped, and named when blank.
fn quoted(given: &str) -> String {
    if given.trim().is_empty() {
        "an empty value".to_owned()
    } else {
        given.escape_debug().to_string()
    }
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
