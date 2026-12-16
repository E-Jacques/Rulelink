//! The contract of a Recipe: a sequence of Steps that the core runs to reach a result.
//!
//! A Recipe keeps no state between two Steps. The core calls [`Recipe::next`] with the whole
//! [`History`] (each Question, its Answer and the memo returned with it) until the Recipe
//! returns [`Step::Done`]. See `docs/architecture/11-recipes.md`.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use rulelink_model::{AddError, DraftError, IdPrefix, RuleDraft, RuleId, RuleStatus};

use crate::{CancellationToken, ConfigResult, RawTable, SourceStorage, StorageError};

/// What the core gives a Recipe when it creates it. The Recipe keeps what it needs.
#[derive(Clone, Debug)]
pub struct RecipeContext {
    /// The directory that holds `rulelink.toml`.
    pub project_root: PathBuf,
    /// The cancellation signal of the process.
    pub cancel: CancellationToken,
    /// Where the Rules the Recipe finds go.
    pub destination: Destination,
}

/// Where a Recipe puts the Rules it finds, and so who numbers them and skips duplicates.
#[derive(Clone)]
pub enum Destination {
    /// The project's own Source: Rulelink numbers each new Rule with `id_prefix`, and skips
    /// a statement the Source already holds.
    Source {
        /// The Source, built from `rulelink.toml`.
        storage: Arc<dyn SourceStorage>,
        /// The prefix of the Identifiers the project allocates.
        id_prefix: IdPrefix,
    },
    /// A service that numbers the new Rules and skips the duplicates itself, such as a
    /// Remote.
    Receiver(Arc<dyn CandidateReceiver>),
}

impl std::fmt::Debug for Destination {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Source { id_prefix, .. } => f
                .debug_struct("Source")
                .field("id_prefix", id_prefix)
                .finish_non_exhaustive(),
            Self::Receiver(_) => f.write_str("Receiver"),
        }
    }
}

/// A candidate Rule a Recipe found, under the name its source gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// What output names it by: `proposal 2`, `FAC-12`.
    pub label: String,
    /// The Rule, checked.
    pub draft: RuleDraft,
}

/// What a receiver did with one candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// The candidate's label.
    pub label: String,
    /// Its title.
    pub title: String,
    /// Created, or skipped as the duplicate of an existing Rule.
    pub outcome: ReceivedAs,
}

/// Whether a candidate became a Rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceivedAs {
    /// A `proposed` Rule was created under this Identifier.
    Created(RuleId),
    /// Nothing was created: this Rule has the same statement.
    DuplicateOf(RuleId),
}

/// Something that takes candidate Rules, numbers the new ones and skips duplicates, such as
/// a Remote.
#[async_trait]
pub trait CandidateReceiver: Send + Sync {
    /// Sends `candidates`; returns one [`Received`] per candidate, in the same order.
    ///
    /// # Errors
    /// [`RecipeError::Service`] when the receiver fails or refuses them.
    async fn receive(&self, candidates: Vec<Candidate>) -> Result<Vec<Received>, RecipeError>;
}

/// The identifier of a Question, unique within its Recipe. `--answer <id>=<value>` names it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuestionId(pub String);

impl QuestionId {
    /// The identifier as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for QuestionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for QuestionId {
    fn from(id: &str) -> Self {
        Self(id.to_owned())
    }
}

/// A Question the core asks for a Recipe, described the same way whatever the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// Its identifier.
    pub id: QuestionId,
    /// What to ask, as one sentence. Shown as given, never interpreted.
    pub text: String,
    /// What kind of Answer it takes.
    pub kind: QuestionKind,
}

/// The kinds of Question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionKind {
    /// Free text: the Answer is one value.
    Text,
    /// `yes` or `no`.
    YesNo,
    /// One option of a list, or several when `multiple`.
    Choice {
        /// The options, in the order to show them.
        options: Vec<Choice>,
        /// Whether several options may be chosen.
        multiple: bool,
    },
}

/// One option of a choice Question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// What the Answer holds when this option is chosen.
    pub id: String,
    /// What the person reads.
    pub label: String,
}

/// The Answer to a Question, of the Question's kind. The application turns what the person
/// typed into it (`y` into `YesNo(true)`, an option's number into its identifier); the Recipe
/// decides whether it is acceptable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// To a [`QuestionKind::Text`] Question: the text, as typed.
    Text(String),
    /// To a [`QuestionKind::YesNo`] Question.
    YesNo(bool),
    /// To a [`QuestionKind::Choice`] Question: the identifiers of the chosen options, in the
    /// order given.
    Choice(Vec<String>),
}

impl Answer {
    /// The text, for an Answer to a text Question.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Yes or no, for an Answer to a yes/no Question.
    #[must_use]
    pub fn yes_no(&self) -> Option<bool> {
        match self {
            Self::YesNo(yes) => Some(*yes),
            _ => None,
        }
    }

    /// The chosen option identifiers, for an Answer to a choice Question.
    #[must_use]
    pub fn chosen(&self) -> Option<&[String]> {
        match self {
            Self::Choice(ids) => Some(ids),
            _ => None,
        }
    }
}

/// Opaque data a Recipe returns with a Step and finds again in the [`History`]. The core
/// stores it without reading it, so the Recipe does not fetch the same data twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memo(pub String);

/// What a Recipe changed, for the application to show in its own way (sentences in the
/// terminal, records in a machine-readable output). Empty when nothing changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Each change, in the order the Recipe made or considered it.
    pub changes: Vec<Change>,
}

/// One thing a Recipe did, or chose not to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A Rule was created.
    Created {
        /// Its new Identifier.
        rule: RuleId,
        /// Its status.
        status: RuleStatus,
        /// Its title.
        title: String,
    },
    /// A proposal was not imported: its statement is already known.
    Skipped {
        /// What its source names it by: its position in a file (`proposal 2`) or the key of
        /// its issue (`FAC-12`).
        proposal: String,
        /// Its title.
        title: String,
        /// Where the statement is already found.
        same_as: SameAs,
    },
    /// A candidate found in an outside source was not imported: it is not a valid Rule.
    NotImported {
        /// What its source names it by, as for [`Change::Skipped`].
        proposal: String,
        /// Its title, as found.
        title: String,
        /// Why it is not a valid Rule.
        reason: DraftError,
    },
}

/// Where the statement of a skipped proposal is already found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SameAs {
    /// A Rule of the Source, in any status.
    Rule(RuleId),
    /// An earlier proposal of the same run.
    Proposal {
        /// What its source names it by. Several Rules of one issue share it.
        proposal: String,
        /// Its title, which tells apart the Rules of one issue.
        title: String,
    },
}

/// What the Recipe wants the core to do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Ask a Question and add its Answer to the history.
    Ask(Question),
    /// Pass a warning on to the person.
    Warn(String),
    /// Refuse the last Answer to `question`, for `reason`.
    Reject {
        /// The Question whose last Answer is refused.
        question: QuestionId,
        /// Why, as one sentence for the person.
        reason: String,
    },
    /// End the run.
    Done(Summary),
}

/// A Step with the memo the core keeps with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Next {
    /// The Step.
    pub step: Step,
    /// What to keep in the history with it.
    pub memo: Option<Memo>,
}

impl From<Step> for Next {
    fn from(step: Step) -> Self {
        Self { step, memo: None }
    }
}

/// What happened at one Step of the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A Question was asked and answered.
    Asked {
        /// The Question.
        question: Question,
        /// Its Answer.
        answer: Answer,
    },
    /// A warning was passed on.
    Warned(String),
    /// The last Answer to `question` was refused.
    Rejected {
        /// The Question.
        question: QuestionId,
        /// Why.
        reason: String,
    },
}

/// One Step of the history, with its memo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// What happened.
    pub event: Event,
    /// What the Recipe returned with the Step.
    pub memo: Option<Memo>,
}

/// Everything that happened in a run, oldest first. The core appends to it; a Recipe reads it.
///
/// ```
/// use rulelink_adapter_sdk::{Answer, Entry, Event, History, Question, QuestionKind};
///
/// let question = Question { id: "path".into(), text: "Which file?".into(), kind: QuestionKind::Text };
/// let mut history = History::default();
/// history.push(Entry {
///     event: Event::Asked { question, answer: Answer::Text("p.json".into()) },
///     memo: None,
/// });
/// assert_eq!(history.answer(&"path".into()).and_then(Answer::text), Some("p.json"));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History(Vec<Entry>);

impl History {
    /// Every entry, oldest first.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    /// Appends an entry.
    pub fn push(&mut self, entry: Entry) {
        self.0.push(entry);
    }

    /// The last Answer given to `question`, if it was asked.
    #[must_use]
    pub fn answer(&self, question: &QuestionId) -> Option<&Answer> {
        self.asked(question).map(|(answer, _)| answer)
    }

    /// The memo kept with the last time `question` was asked.
    #[must_use]
    pub fn memo(&self, question: &QuestionId) -> Option<&Memo> {
        self.asked(question).and_then(|(_, memo)| memo)
    }

    fn asked(&self, id: &QuestionId) -> Option<(&Answer, Option<&Memo>)> {
        self.0.iter().rev().find_map(|entry| match &entry.event {
            Event::Asked { question, answer } if question.id == *id => {
                Some((answer, entry.memo.as_ref()))
            }
            _ => None,
        })
    }
}

/// Whether a Recipe can work, as [`Recipe::prepare`] finds.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Preparation {
    /// It can run.
    Ready,
    /// The person must authenticate first; the message says how.
    NeedsAuthentication(String),
}

/// Why a Recipe failed. The core files each variant under its own category.
#[derive(Debug, thiserror::Error)]
pub enum RecipeError {
    /// What the person gave, or what it names (such as a file), is refused.
    #[error(transparent)]
    Input(Box<dyn std::error::Error + Send + Sync>),
    /// The Source failed.
    #[error(transparent)]
    Storage(StorageError),
    /// The Source holds the highest Identifier number.
    #[error(transparent)]
    IdentifiersExhausted(AddError),
    /// An outside service failed or refused the request.
    #[error("{0}")]
    Service(String),
    /// A fault of the Recipe itself.
    #[error("{0}")]
    Internal(String),
}

/// What every Recipe implements. The core builds it, prepares it, then calls [`next`] until it
/// returns [`Step::Done`].
///
/// [`next`]: Recipe::next
#[async_trait]
pub trait Recipe: Send + Sync {
    /// Validates `settings`, the Recipe's own `[recipe.<id>]` block, and builds the Recipe. It
    /// contacts nothing.
    ///
    /// # Errors
    /// [`ConfigError`](crate::ConfigError) holding every problem found in the settings.
    fn create(settings: RawTable, context: &RecipeContext) -> ConfigResult<Self>
    where
        Self: Sized;

    /// The identifier: lower-case letters, digits and `-`, as `<service>-<action>`.
    fn id(&self) -> &'static str;

    /// What the Recipe does, including whether it imports, exports or changes data.
    fn description(&self) -> &'static str;

    /// Checks the Recipe can work, such as that its credentials are accepted.
    ///
    /// # Errors
    /// [`RecipeError`] when the check itself fails.
    async fn prepare(&self) -> Result<Preparation, RecipeError>;

    /// The next Step, given everything that happened so far. The Recipe does its work
    /// (reading outside services, writing through the Source) inside this call.
    ///
    /// # Errors
    /// [`RecipeError`]; the run stops, and what earlier Steps wrote stays written.
    async fn next(&self, history: &History) -> Result<Next, RecipeError>;
}
