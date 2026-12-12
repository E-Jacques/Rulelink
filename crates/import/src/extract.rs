//! Extraction of candidate Rules from the text of an item, such as a Jira issue — the
//! `RegexExtractor` Strategy of 05, section 4.2.

use regex::Regex;
use rulelink_model::{DraftError, Origin, RuleDraft};

use crate::Proposals;
use crate::proposals::Labelled;

/// A Rule found in an item, not checked yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// What the item is called in output, such as an issue key.
    pub label: String,
    /// The title found.
    pub title: String,
    /// The statement found; the title when the pattern gives none.
    pub statement: String,
    /// The module found, if the pattern gives one.
    pub module: Option<String>,
    /// Where the Rule comes from: the item.
    pub origin: Origin,
}

/// A candidate that is not a valid Rule, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The label of its item.
    pub label: String,
    /// Its title, as found.
    pub title: String,
    /// Why it is not a valid Rule.
    pub reason: DraftError,
}

/// Why a pattern is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatternError {
    /// It is not a regular expression this version can run.
    #[error("{0}")]
    Invalid(String),
    /// It gives no title.
    #[error("it has no `title` group: name the part holding the title with (?P<title>…)")]
    NoTitle,
}

/// Finds the Rules written in a text with a regular expression: each match is one
/// candidate. Named groups give the values: `title` (required), `statement` and `module`.
///
/// ```
/// use rulelink_import::RegexExtractor;
/// use rulelink_model::Origin;
///
/// let extractor = RegexExtractor::new(RegexExtractor::DEFAULT_PATTERN).unwrap();
/// let origin = Origin::new("jira", Some("FAC-1"), None).unwrap();
/// let text = "Context\nRULE FACT_1 : Invoices are numbered\nRULE FACT_2 : Discounts are capped";
/// let found = extractor.extract("FAC-1", text, &origin);
/// assert_eq!(found.len(), 2);
/// assert_eq!(found[1].statement, "Discounts are capped");
/// ```
#[derive(Debug, Clone)]
pub struct RegexExtractor {
    regex: Regex,
}

impl RegexExtractor {
    /// `RULE <code> : <title>`, one per line; the title is also the statement. Spaces are
    /// matched as `[ \t]`, never `\s`, so that a match cannot run on to the next line.
    pub const DEFAULT_PATTERN: &'static str =
        r"(?m)^[ \t]*RULE[ \t]+(?P<code>[A-Za-z0-9_-]+)[ \t]*:[ \t]*(?P<title>.+?)[ \t]*$";

    /// An extractor for `pattern`. The `regex` crate matches in linear time and limits the
    /// size of a compiled pattern, so no pattern can hang a run.
    ///
    /// # Errors
    /// [`PatternError`] if `pattern` does not compile or has no `title` group.
    pub fn new(pattern: &str) -> Result<Self, PatternError> {
        let regex = Regex::new(pattern).map_err(|err| PatternError::Invalid(err.to_string()))?;
        if !regex.capture_names().flatten().any(|name| name == "title") {
            return Err(PatternError::NoTitle);
        }
        Ok(Self { regex })
    }

    /// Every candidate of `text`, in order, each from `origin` and labelled `label`. A match
    /// whose title is blank is not a candidate.
    #[must_use]
    pub fn extract(&self, label: &str, text: &str, origin: &Origin) -> Vec<Candidate> {
        self.regex
            .captures_iter(text)
            .filter_map(|found| {
                let group = |name: &str| {
                    found
                        .name(name)
                        .map(|m| m.as_str().trim())
                        .filter(|value| !value.is_empty())
                };
                let title = group("title")?;
                Some(Candidate {
                    label: label.to_owned(),
                    title: title.to_owned(),
                    statement: group("statement").unwrap_or(title).to_owned(),
                    module: group("module").map(str::to_owned),
                    origin: origin.clone(),
                })
            })
            .collect()
    }
}

impl Proposals {
    /// The candidates that are valid Rules, as proposals labelled by their item, and the
    /// others with the reason they are refused.
    #[must_use]
    pub fn from_candidates(candidates: Vec<Candidate>) -> (Self, Vec<Refused>) {
        let mut drafts = Vec::with_capacity(candidates.len());
        let mut refused = Vec::new();
        for candidate in candidates {
            let draft = RuleDraft::new(
                &candidate.title,
                &candidate.statement,
                &[],
                candidate.module.as_deref(),
                &[],
                &[],
                &[],
            );
            match draft {
                Ok(draft) => drafts.push(Labelled {
                    label: candidate.label,
                    draft: draft.with_origin(candidate.origin),
                }),
                Err(reason) => refused.push(Refused {
                    label: candidate.label,
                    title: candidate.title,
                    reason,
                }),
            }
        }
        (Self(drafts), refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> Origin {
        Origin::new("jira", Some("FAC-1"), None).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn named_groups_give_title_statement_and_module() {
        let extractor =
            RegexExtractor::new(r"(?m)^BR (?P<module>\w+) (?P<title>[^|]+?) \| (?P<statement>.+)$")
                .unwrap_or_else(|e| panic!("{e}"));
        let found = extractor.extract(
            "FAC-1",
            "BR billing Capped | A discount is capped.",
            &origin(),
        );
        assert_eq!(found[0].title, "Capped");
        assert_eq!(found[0].statement, "A discount is capped.");
        assert_eq!(found[0].module.as_deref(), Some("billing"));
    }

    #[test]
    fn the_default_pattern_never_takes_the_next_line_as_a_title() {
        let extractor =
            RegexExtractor::new(RegexExtractor::DEFAULT_PATTERN).unwrap_or_else(|e| panic!("{e}"));
        let text = "RULE FACT_4 :\nA paragraph that is no Rule.\nRULE FACT_5 : Real";
        let titles: Vec<String> = extractor
            .extract("FAC-1", text, &origin())
            .into_iter()
            .map(|c| c.title)
            .collect();
        assert_eq!(titles, ["Real"]);
    }

    #[test]
    fn a_pattern_must_compile_and_give_a_title() {
        assert_eq!(
            RegexExtractor::new("RULE (?P<code>")
                .err()
                .map(|e| matches!(e, PatternError::Invalid(_))),
            Some(true)
        );
        assert_eq!(
            RegexExtractor::new(r"RULE (?P<code>\w+)").err(),
            Some(PatternError::NoTitle)
        );
    }

    #[test]
    fn a_text_without_rules_gives_nothing_and_blank_titles_are_skipped() {
        let extractor =
            RegexExtractor::new(RegexExtractor::DEFAULT_PATTERN).unwrap_or_else(|e| panic!("{e}"));
        let found = extractor.extract("FAC-1", "No rule here.\nRULE X : ", &origin());
        assert_eq!(found, []);
    }

    #[test]
    fn an_invalid_candidate_is_refused_and_the_others_kept() {
        let candidate = |title: &str| Candidate {
            label: "FAC-1".to_owned(),
            title: title.to_owned(),
            statement: "A statement.".to_owned(),
            module: None,
            origin: origin(),
        };
        let (proposals, refused) =
            Proposals::from_candidates(vec![candidate("Fine"), candidate(&"x".repeat(121))]);
        assert_eq!(proposals.len(), 1);
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].label, "FAC-1");
    }
}
