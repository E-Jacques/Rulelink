//! Runs a Recipe Step by Step, keeping the history it is given back each time (Memento).

use std::collections::HashSet;

use rulelink_adapter_sdk::{
    CancellationToken, Entry, Event, History, Memo, Next, Question, QuestionId, Recipe, Step,
    Summary,
};

use super::asker::{Asker, Reply};
use crate::{Error, InputError};

/// Most Steps of one run. A Recipe that never ends is a fault of the Recipe.
const MAX_STEPS: usize = 10_000;

/// What the person is told when the run stops before the end.
const KEPT: &str = "what earlier Steps wrote stays written";

/// Calls `recipe` until it is done, asking its Questions through `asker`.
pub(crate) async fn run(
    recipe: &dyn Recipe,
    asker: &mut dyn Asker,
    cancel: &CancellationToken,
) -> Result<Summary, Error> {
    let mut run = Run::default();
    for _ in 0..MAX_STEPS {
        if cancel.is_cancelled() {
            return Err(Error::Interrupted(format!("the run was stopped; {KEPT}")));
        }
        let Next { step, memo } = recipe.next(&run.history).await?;
        match step {
            Step::Done(summary) => return Ok(summary),
            Step::Ask(question) => {
                let event = run.ask(asker, question).await?;
                run.history.push(Entry { event, memo });
            }
            Step::Warn(message) => {
                asker.warn(&message)?;
                run.history.push(Entry {
                    event: Event::Warned(message),
                    memo,
                });
            }
            Step::Reject { question, reason } => run.reject(asker, question, reason, memo).await?,
        }
    }
    Err(Error::Internal(format!(
        "Recipe {} did not end after {MAX_STEPS} Steps",
        recipe.id()
    )))
}

/// The state of one run, held by the core.
#[derive(Default)]
struct Run {
    history: History,
    /// The Questions whose last Answer was given in advance.
    in_advance: HashSet<QuestionId>,
}

impl Run {
    async fn ask(&mut self, asker: &mut dyn Asker, question: Question) -> Result<Event, Error> {
        match asker.ask(&question).await? {
            Reply::Answer { answer, in_advance } => {
                if in_advance {
                    self.in_advance.insert(question.id.clone());
                } else {
                    self.in_advance.remove(&question.id);
                }
                Ok(Event::Asked { question, answer })
            }
            Reply::Cancelled => Err(Error::Interrupted(format!(
                "no Answer to Question {}; {KEPT}",
                question.id
            ))),
        }
    }

    /// Stops the run if the refused Answer was given in advance; otherwise shows why and asks
    /// the Question again.
    async fn reject(
        &mut self,
        asker: &mut dyn Asker,
        id: QuestionId,
        reason: String,
        memo: Option<Memo>,
    ) -> Result<(), Error> {
        let Some((question, asked_memo)) = self.last_question(&id) else {
            return Err(Error::Internal(format!(
                "a Recipe refused an Answer to {id}, which it never asked"
            )));
        };
        if self.in_advance.contains(&id) {
            return Err(InputError::RefusedAnswer {
                question: id,
                reason,
            }
            .into());
        }
        asker.warn(&reason)?;
        self.history.push(Entry {
            event: Event::Rejected {
                question: id,
                reason,
            },
            memo,
        });
        // The Question asked again keeps the memo it was first asked with, such as the
        // options the Recipe listed, so the Recipe never fetches them twice.
        let event = self.ask(asker, question).await?;
        self.history.push(Entry {
            event,
            memo: asked_memo,
        });
        Ok(())
    }

    /// The last time `id` was asked, with the memo kept then.
    fn last_question(&self, id: &QuestionId) -> Option<(Question, Option<Memo>)> {
        self.history
            .entries()
            .iter()
            .rev()
            .find_map(|entry| match &entry.event {
                Event::Asked { question, .. } if question.id == *id => {
                    Some((question.clone(), entry.memo.clone()))
                }
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use rulelink_adapter_sdk::{
        Answer, Change, ConfigResult, Memo, Preparation, QuestionKind, RawTable, RecipeContext,
        RecipeError,
    };
    use rulelink_model::{RuleId, RuleStatus};

    use super::*;

    /// Asks `name` (with a memo), refuses `wrong`, and is done creating one Rule whose title
    /// holds the accepted name and the memo it finds in the history.
    struct Greeter;

    #[async_trait]
    impl Recipe for Greeter {
        fn create(_: RawTable, _: &RecipeContext) -> ConfigResult<Self> {
            unreachable!("built directly")
        }
        fn id(&self) -> &'static str {
            "test-greet"
        }
        fn description(&self) -> &'static str {
            "Greets."
        }
        async fn prepare(&self) -> Result<Preparation, RecipeError> {
            Ok(Preparation::Ready)
        }
        async fn next(&self, history: &History) -> Result<Next, RecipeError> {
            let id = QuestionId::from("name");
            let Some(answer) = history.answer(&id) else {
                let question = Question {
                    id,
                    text: "Name?".to_owned(),
                    kind: QuestionKind::Text,
                };
                return Ok(Next {
                    step: Step::Ask(question),
                    memo: Some(Memo("listed".to_owned())),
                });
            };
            if answer.text() == Some("wrong") {
                let reason = "not that one".to_owned();
                return Ok(Step::Reject {
                    question: id,
                    reason,
                }
                .into());
            }
            let memo = history.memo(&QuestionId::from("name")).cloned();
            let title = format!("{} {:?}", answer.text().unwrap_or("?"), memo.map(|m| m.0));
            let rule = RuleId::parse("RULE-001", "id")
                .map_err(|e| RecipeError::Internal(e.to_string()))?;
            let changes = vec![Change::Created {
                rule,
                status: RuleStatus::Proposed,
                title,
            }];
            Ok(Step::Done(Summary { changes }).into())
        }
    }

    /// Gives each reply in turn, and records the warnings.
    struct Script {
        replies: Vec<Reply>,
        warnings: Vec<String>,
    }

    #[async_trait(?Send)]
    impl Asker for Script {
        async fn ask(&mut self, _: &Question) -> Result<Reply, Error> {
            Ok(self.replies.remove(0))
        }
        fn warn(&mut self, message: &str) -> Result<(), Error> {
            self.warnings.push(message.to_owned());
            Ok(())
        }
    }

    fn reply(value: &str, in_advance: bool) -> Reply {
        Reply::Answer {
            answer: Answer::Text(value.to_owned()),
            in_advance,
        }
    }

    async fn run_with(
        replies: Vec<Reply>,
        cancel: &CancellationToken,
    ) -> (Result<Summary, Error>, Vec<String>) {
        let mut script = Script {
            replies,
            warnings: Vec::new(),
        };
        let result = run(&Greeter, &mut script, cancel).await;
        (result, script.warnings)
    }

    #[tokio::test]
    async fn a_refused_typed_answer_is_explained_and_asked_again() {
        let replies = vec![reply("wrong", false), reply("Ada", false)];
        let (result, warnings) = run_with(replies, &CancellationToken::default()).await;
        let summary = result.unwrap_or_else(|e| panic!("{e}"));
        assert!(
            matches!(summary.changes.as_slice(), [Change::Created { title, .. }] if title == "Ada Some(\"listed\")"),
            "{summary:?}"
        );
        assert_eq!(warnings, ["not that one"]);
    }

    #[tokio::test]
    async fn a_refused_answer_given_in_advance_stops_the_run() {
        let replies = vec![reply("wrong", true)];
        let (result, _) = run_with(replies, &CancellationToken::default()).await;
        assert!(
            matches!(
                result,
                Err(Error::Input(InputError::RefusedAnswer { ref reason, .. }))
                    if reason == "not that one"
            ),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn no_answer_or_ctrl_c_interrupts_the_run() {
        let (result, _) = run_with(vec![Reply::Cancelled], &CancellationToken::default()).await;
        assert!(matches!(result, Err(Error::Interrupted(_))), "{result:?}");
        let cancel = CancellationToken::default();
        cancel.cancel();
        let (result, _) = run_with(Vec::new(), &cancel).await;
        assert!(matches!(result, Err(Error::Interrupted(_))), "{result:?}");
    }
}
