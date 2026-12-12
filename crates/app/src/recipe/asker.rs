//! How a Question reaches the person (`Asker`, an Adapter port) and the Answers given in
//! advance with `--answer` (`PresetAnswers`, a Decorator of the port).

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use rulelink_adapter_sdk::{Answer, Question, QuestionId, QuestionKind};

use crate::{Error, InputError};

/// What the person did with a Question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// They answered.
    Answer {
        /// The Answer.
        answer: Answer,
        /// Whether it was given in advance (`--answer`) rather than asked.
        in_advance: bool,
    },
    /// They stopped the run instead (Ctrl-C, end of input).
    Cancelled,
}

/// The port through which the core asks a Question and passes messages on. Each application
/// asks in its own way: the CLI in the terminal.
#[async_trait(?Send)]
pub trait Asker {
    /// Asks `question` and waits for the Answer.
    ///
    /// # Errors
    /// [`Error`] when the application cannot ask, such as an unwritable terminal.
    async fn ask(&mut self, question: &Question) -> Result<Reply, Error>;

    /// Passes a warning on to the person; the run goes on.
    ///
    /// # Errors
    /// [`Error`] when it cannot be shown.
    fn warn(&mut self, message: &str) -> Result<(), Error>;
}

/// Answers from `--answer` first, each one once; asks the wrapped [`Asker`] otherwise.
pub(crate) struct PresetAnswers<'a> {
    answers: BTreeMap<QuestionId, Vec<String>>,
    asked: BTreeSet<QuestionId>,
    inner: &'a mut dyn Asker,
}

impl<'a> PresetAnswers<'a> {
    /// Reads each `<id>=<value>`, split at the first `=`. A repeated `<id>` gives several
    /// values, in the order given. They become an Answer when their Question is asked.
    pub(crate) fn parse(raw: &[String], inner: &'a mut dyn Asker) -> Result<Self, Error> {
        let mut answers: BTreeMap<QuestionId, Vec<String>> = BTreeMap::new();
        for given in raw {
            match given.split_once('=') {
                Some((id, value)) if !id.is_empty() => {
                    answers.entry(id.into()).or_default().push(value.to_owned());
                }
                _ => return Err(InputError::MalformedAnswer(given.clone()).into()),
            }
        }
        Ok(Self {
            answers,
            asked: BTreeSet::new(),
            inner,
        })
    }

    /// The Questions asked so far, by identifier.
    pub(crate) fn asked(&self) -> &BTreeSet<QuestionId> {
        &self.asked
    }

    /// The `--answer` identifiers no Question used.
    pub(crate) fn unused(&self) -> impl Iterator<Item = &QuestionId> {
        self.answers.keys().filter(|id| !self.asked.contains(*id))
    }
}

#[async_trait(?Send)]
impl Asker for PresetAnswers<'_> {
    async fn ask(&mut self, question: &Question) -> Result<Reply, Error> {
        self.asked.insert(question.id.clone());
        match self.answers.remove(&question.id) {
            Some(values) => Ok(Reply::Answer {
                answer: answer(&question.kind, values).map_err(|reason| {
                    InputError::RefusedAnswer {
                        question: question.id.clone(),
                        reason,
                    }
                })?,
                in_advance: true,
            }),
            None => self.inner.ask(question).await,
        }
    }

    fn warn(&mut self, message: &str) -> Result<(), Error> {
        self.inner.warn(message)
    }
}

/// `yes` or `no` as typed, in any case, with `y` and `n` for short.
#[must_use]
pub fn yes_no(typed: &str) -> Option<bool> {
    match typed.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Some(true),
        "n" | "no" => Some(false),
        _ => None,
    }
}

/// The `--answer` values given for a Question, as an Answer of its kind: one text, one yes or
/// no, or option identifiers (which the Recipe judges).
fn answer(kind: &QuestionKind, mut values: Vec<String>) -> Result<Answer, String> {
    let one = |values: &mut Vec<String>| match values.len() {
        1 => Ok(values.remove(0)),
        n => Err(format!("give one value, not {n}")),
    };
    match kind {
        QuestionKind::Text => one(&mut values).map(Answer::Text),
        QuestionKind::YesNo => {
            let value = one(&mut values)?;
            yes_no(&value)
                .map(Answer::YesNo)
                .ok_or_else(|| format!("`{value}`: give yes or no"))
        }
        QuestionKind::Choice { .. } => Ok(Answer::Choice(values)),
    }
}

#[cfg(test)]
mod tests {
    use rulelink_adapter_sdk::QuestionKind;

    use super::*;

    /// Answers every Question with `asked`, and records the warnings.
    #[derive(Default)]
    struct Person(Vec<String>);

    #[async_trait(?Send)]
    impl Asker for Person {
        async fn ask(&mut self, _: &Question) -> Result<Reply, Error> {
            Ok(Reply::Answer {
                answer: Answer::Text("asked".to_owned()),
                in_advance: false,
            })
        }

        fn warn(&mut self, message: &str) -> Result<(), Error> {
            self.0.push(message.to_owned());
            Ok(())
        }
    }

    fn question(id: &str) -> Question {
        asking(id, QuestionKind::Text)
    }

    fn asking(id: &str, kind: QuestionKind) -> Question {
        Question {
            id: id.into(),
            text: "?".to_owned(),
            kind,
        }
    }

    fn choice() -> QuestionKind {
        QuestionKind::Choice {
            options: Vec::new(),
            multiple: true,
        }
    }

    fn raw(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[tokio::test]
    async fn a_preset_answer_is_used_once_then_the_person_is_asked() {
        let mut person = Person::default();
        let given = raw(&["jql=a = b", "issue=X", "issue=Y", "go=Y"]);
        let mut preset =
            PresetAnswers::parse(&given, &mut person).unwrap_or_else(|e| panic!("{e}"));
        let first = preset.ask(&question("jql")).await.ok();
        assert_eq!(
            first,
            Some(Reply::Answer {
                answer: Answer::Text("a = b".to_owned()),
                in_advance: true
            })
        );
        let several = preset.ask(&asking("issue", choice())).await.ok();
        assert!(
            matches!(several, Some(Reply::Answer { answer: Answer::Choice(ids), .. }) if ids == ["X", "Y"])
        );
        let go = preset.ask(&asking("go", QuestionKind::YesNo)).await.ok();
        assert!(matches!(
            go,
            Some(Reply::Answer {
                answer: Answer::YesNo(true),
                ..
            })
        ));
        let again = preset.ask(&question("jql")).await.ok();
        assert!(matches!(
            again,
            Some(Reply::Answer {
                in_advance: false,
                ..
            })
        ));
        assert_eq!(preset.unused().count(), 0);
    }

    #[test]
    fn an_answer_needs_an_identifier_and_an_equals_sign() {
        for bad in ["value", "=value"] {
            let mut person = Person::default();
            let parsed = PresetAnswers::parse(&raw(&[bad]), &mut person);
            assert!(
                matches!(parsed, Err(Error::Input(InputError::MalformedAnswer(ref s))) if s == bad)
            );
        }
        let mut person = Person::default();
        assert!(PresetAnswers::parse(&raw(&["empty="]), &mut person).is_ok());
    }

    #[tokio::test]
    async fn an_answer_that_does_not_fit_its_question_is_refused_naming_it() {
        for (given, kind, reason) in [
            (
                &["path=a", "path=b"][..],
                QuestionKind::Text,
                "give one value, not 2",
            ),
            (
                &["path=maybe"][..],
                QuestionKind::YesNo,
                "`maybe`: give yes or no",
            ),
        ] {
            let mut person = Person::default();
            let mut preset =
                PresetAnswers::parse(&raw(given), &mut person).unwrap_or_else(|e| panic!("{e}"));
            let refused = preset.ask(&asking("path", kind)).await;
            assert!(
                matches!(
                    &refused,
                    Err(Error::Input(InputError::RefusedAnswer { question, reason: r }))
                        if question.as_str() == "path" && r == reason
                ),
                "{refused:?}"
            );
        }
    }

    #[test]
    fn yes_and_no_are_read_in_any_case_and_short() {
        for (typed, read) in [
            ("Y", Some(true)),
            (" yes ", Some(true)),
            ("No", Some(false)),
        ] {
            assert_eq!(yes_no(typed), read);
        }
        assert_eq!(yes_no("maybe"), None);
    }
}
