//! The proposals file: `{"proposals": [{"title", "statement", ...}]}`.

use rulelink_model::{DraftError, Origin, RuleDraft};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::value::RawValue;

use crate::{InvalidProposal, ProposalProblem, ProposalsError};

/// Largest proposals file accepted, in bytes (2 MiB).
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// `origin.kind` of a proposal that names no origin.
const DEFAULT_ORIGIN_KIND: &str = "import";

/// The proposals to import, every one valid and with an origin, in order, each with the
/// label output names it by (`proposal 2` for a file, an issue key for Jira).
///
/// Only [`Proposals::parse`] and [`Proposals::from_candidates`] build it, so nothing
/// unchecked reaches [`crate::import`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposals(pub(crate) Vec<Labelled>);

/// A proposal and what output names it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Labelled {
    pub(crate) label: String,
    pub(crate) draft: RuleDraft,
}

/// The top level of the file. `$schema` is a JSON annotation: accepted, never read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileFields<'a> {
    #[serde(rename = "$schema", default)]
    _schema: IgnoredAny,
    #[serde(borrow)]
    proposals: Vec<&'a RawValue>,
}

/// One proposal as written. `id` and `status` are accepted with any value and ignored:
/// Rulelink allocates the Identifier, and an imported Rule is always `proposed`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposalFields<'a> {
    title: String,
    statement: String,
    #[serde(default, deserialize_with = "present")]
    module: Option<String>,
    #[serde(default)]
    applications: Vec<String>,
    #[serde(default, borrow, deserialize_with = "present")]
    scope: Option<&'a RawValue>,
    #[serde(default, borrow, deserialize_with = "present")]
    origin: Option<&'a RawValue>,
    #[serde(rename = "id", default)]
    _id: IgnoredAny,
    #[serde(rename = "status", default)]
    _status: IgnoredAny,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeFields {
    #[serde(default)]
    covered: Vec<String>,
    #[serde(default)]
    excluded: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OriginFields {
    kind: String,
    #[serde(rename = "ref", default, deserialize_with = "present")]
    reference: Option<String>,
    #[serde(default, deserialize_with = "present")]
    url: Option<String>,
}

impl Proposals {
    /// Reads the text of a proposals file and checks every proposal as `rulelink rules add`
    /// checks its values. A proposal without `origin` gets `{"kind": "import"}`.
    ///
    /// ```
    /// use rulelink_import::Proposals;
    ///
    /// let text = r#"{"proposals": [{"title": "Invoice has a number", "statement": "Every invoice has a number."}]}"#;
    /// assert_eq!(Proposals::parse(text).map(|p| p.len()).ok(), Some(1));
    /// assert!(Proposals::parse(r#"{"proposals": [{"title": "T"}]}"#).is_err());
    /// ```
    ///
    /// # Errors
    /// [`ProposalsError::Invalid`] listing every invalid proposal; the other variants when the
    /// text itself is not a proposals file.
    pub fn parse(text: &str) -> Result<Self, ProposalsError> {
        if text.starts_with('\u{FEFF}') {
            return Err(ProposalsError::ByteOrderMark);
        }
        // serde would also read the top-level struct from an array, by position.
        if !is_object(text) {
            return Err(ProposalsError::NotAnObject);
        }
        let file: FileFields<'_> = serde_json::from_str(text).map_err(|err| {
            if err.is_data() {
                ProposalsError::WrongShape(err)
            } else {
                ProposalsError::Malformed(err)
            }
        })?;
        let mut drafts = Vec::with_capacity(file.proposals.len());
        let mut invalid = Vec::new();
        for (index, raw) in file.proposals.into_iter().enumerate() {
            match draft(raw) {
                Ok(draft) => drafts.push(Labelled {
                    label: format!("proposal {}", index + 1),
                    draft,
                }),
                Err(problem) => invalid.push(InvalidProposal {
                    number: index + 1,
                    problem,
                }),
            }
        }
        if invalid.is_empty() {
            Ok(Self(drafts))
        } else {
            Err(ProposalsError::Invalid(invalid))
        }
    }

    /// How many proposals the file holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Each proposal, in file order, with what output names it by (`proposal 2`, `FAC-12`):
    /// for a receiver that reconciles them itself, such as a Remote.
    #[must_use]
    pub fn into_labelled(self) -> Vec<(String, RuleDraft)> {
        self.0.into_iter().map(|l| (l.label, l.draft)).collect()
    }

    /// Whether the file holds no proposal.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The draft of one proposal, or what is wrong with it.
fn draft(raw: &RawValue) -> Result<RuleDraft, ProposalProblem> {
    object::<ProposalFields<'_>>(raw, "a proposal")?.try_into()
}

/// A proposal as written becomes a draft as `rulelink rules add` builds one; without
/// `origin`, it comes from `{"kind": "import"}`.
impl TryFrom<ProposalFields<'_>> for RuleDraft {
    type Error = ProposalProblem;

    fn try_from(fields: ProposalFields<'_>) -> Result<Self, Self::Error> {
        let scope = fields
            .scope
            .map(|raw| object::<ScopeFields>(raw, "`scope`"))
            .transpose()?;
        let (covered, excluded) = scope.map_or_else(Default::default, |s| (s.covered, s.excluded));
        let origin = match fields.origin {
            Some(raw) => object::<OriginFields>(raw, "`origin`")?.try_into()?,
            None => Origin::new(DEFAULT_ORIGIN_KIND, None, None)?,
        };
        let draft = Self::new(
            &fields.title,
            &fields.statement,
            &fields.applications,
            fields.module.as_deref(),
            &covered,
            &excluded,
            &[],
        )?;
        Ok(draft.with_origin(origin))
    }
}

impl TryFrom<OriginFields> for Origin {
    type Error = DraftError;

    fn try_from(fields: OriginFields) -> Result<Self, Self::Error> {
        Self::new(
            &fields.kind,
            fields.reference.as_deref(),
            fields.url.as_deref(),
        )
    }
}

/// An optional value that, when written, must not be `null`: a key is either left out or
/// holds a value, so `null` never stands for a default.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Reads `raw`, which must be a JSON object: serde would read a struct from an array too.
fn object<'a, T: Deserialize<'a>>(
    raw: &'a RawValue,
    what: &'static str,
) -> Result<T, ProposalProblem> {
    if !is_object(raw.get()) {
        return Err(ProposalProblem::NotAnObject { what });
    }
    serde_json::from_str(raw.get()).map_err(|e| ProposalProblem::WrongShape(without_position(&e)))
}

fn is_object(json: &str) -> bool {
    json.trim_start().starts_with('{')
}

/// The message of `err` without its line and column: they count from the start of the
/// proposal, not of the file, so they would mislead.
fn without_position(err: &serde_json::Error) -> String {
    let message = err.to_string();
    let position = format!(" at line {} column {}", err.line(), err.column());
    message
        .strip_suffix(&position)
        .unwrap_or(&message)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(text: &str) -> Vec<String> {
        match Proposals::parse(text) {
            Err(ProposalsError::Invalid(items)) => items.iter().map(ToString::to_string).collect(),
            other => panic!("expected invalid proposals, got {other:?}"),
        }
    }

    fn file(items: &str) -> String {
        format!("{{\"proposals\": [{items}]}}")
    }

    fn single(text: &str) -> RuleDraft {
        let mut parsed = Proposals::parse(text).unwrap_or_else(|e| panic!("{e}")).0;
        assert_eq!(parsed.len(), 1);
        parsed.remove(0).draft
    }

    #[test]
    fn a_proposal_without_origin_comes_from_import() {
        let draft = single(&file(r#"{"title": "T", "statement": "S"}"#));
        let expected = RuleDraft::new("T", "S", &[], None, &[], &[], &[])
            .unwrap_or_else(|e| panic!("{e}"))
            .with_origin(Origin {
                kind: "import".into(),
                reference: None,
                url: None,
            });
        assert_eq!(draft, expected);
    }

    #[test]
    fn every_field_is_read_and_checked_as_by_rules_add() {
        let draft = single(&file(
            r#"{"title": " T ", "statement": "S", "module": "M", "applications": ["a"],
                "scope": {"covered": ["c"], "excluded": ["e"]},
                "origin": {"kind": "jira", "ref": "FAC-1", "url": "https://x"},
                "id": "RULE-9", "status": "validated"}"#,
        ));
        let expected = RuleDraft::new(
            "T",
            "S",
            &["a".into()],
            Some("M"),
            &["c".into()],
            &["e".into()],
            &[],
        )
        .unwrap_or_else(|e| panic!("{e}"))
        .with_origin(
            Origin::new("jira", Some("FAC-1"), Some("https://x")).unwrap_or_else(|e| panic!("{e}")),
        );
        assert_eq!(draft, expected);
    }

    #[test]
    fn id_and_status_may_hold_anything() {
        single(&file(
            r#"{"title": "T", "statement": "S", "id": null, "status": {"x": [1]}}"#,
        ));
    }

    #[test]
    fn a_top_level_schema_is_ignored_and_an_empty_list_is_valid() {
        let parsed = Proposals::parse(r#"{"$schema": "https://x", "proposals": []}"#)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(parsed.is_empty());
    }

    #[test]
    fn every_invalid_proposal_is_listed_by_its_number() {
        let found = problems(&file(
            r#"{"title": "T", "statement": "S"},
               {"title": "T", "statement": " "},
               {"title": "T", "statement": "S", "evidence": []},
               ["T", "S"]"#,
        ));
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[0], "proposal 2: statement must not be empty or blank");
        assert!(
            found[1].starts_with("proposal 3: unknown field `evidence`, expected one of `title`"),
            "{found:?}"
        );
        assert!(!found[1].contains("line"), "{found:?}");
        assert_eq!(found[2], "proposal 4: a proposal must be a JSON object");
    }

    #[test]
    fn each_problem_keeps_its_cause() {
        let Err(ProposalsError::Invalid(items)) = Proposals::parse(&file(
            r#"{"title": "T", "statement": " "}, ["T", "S"], {"title": "T"}"#,
        )) else {
            panic!("expected invalid proposals");
        };
        let found: Vec<_> = items.into_iter().map(|i| (i.number, i.problem)).collect();
        assert!(matches!(
            found.as_slice(),
            [
                (
                    1,
                    ProposalProblem::Draft(DraftError::Empty { field: "statement" })
                ),
                (2, ProposalProblem::NotAnObject { what: "a proposal" }),
                (3, ProposalProblem::WrongShape(_)),
            ]
        ));
    }

    #[test]
    fn nested_objects_are_strict_too() {
        for (item, needle) in [
            (
                r#""scope": [["a"], ["b"]]"#,
                "`scope` must be a JSON object",
            ),
            (r#""origin": ["jira"]"#, "`origin` must be a JSON object"),
            (r#""scope": {"other": []}"#, "unknown field `other`"),
            (r#""origin": {"ref": "X"}"#, "missing field `kind`"),
            (
                r#""origin": {"kind": " "}"#,
                "origin kind must not be empty",
            ),
            (
                r#""scope": {"covered": ["a", "a"]}"#,
                "covered case lists `a`",
            ),
            (r#""title": "U""#, "duplicate field `title`"),
        ] {
            let found = problems(&file(&format!(
                r#"{{"title": "T", "statement": "S", {item}}}"#
            )));
            assert!(found[0].contains(needle), "{item}: {found:?}");
        }
    }

    #[test]
    fn null_is_refused_where_a_value_is_optional() {
        for (item, needle) in [
            (r#""module": null"#, "invalid type: null"),
            (r#""applications": null"#, "invalid type: null"),
            (r#""scope": null"#, "`scope` must be a JSON object"),
            (r#""origin": null"#, "`origin` must be a JSON object"),
            (
                r#""origin": {"kind": "k", "ref": null}"#,
                "invalid type: null",
            ),
        ] {
            let found = problems(&file(&format!(
                r#"{{"title": "T", "statement": "S", {item}}}"#
            )));
            assert!(found[0].contains(needle), "{item}: {found:?}");
        }
    }

    #[test]
    fn control_characters_are_refused_in_any_text() {
        let found = problems(&file(
            r#"{"title": "T", "statement": "S", "origin": {"kind": "a\u0007"}}"#,
        ));
        assert!(
            found[0].contains("origin kind holds the control character U+0007"),
            "{found:?}"
        );
    }

    #[test]
    fn a_file_that_is_not_a_proposals_object_is_refused_as_a_whole() {
        for text in [
            "{ nope",
            "{}",
            r#"{"proposals": {}}"#,
            r#"{"proposals": [], "rules": []}"#,
        ] {
            assert!(
                matches!(
                    Proposals::parse(text),
                    Err(ProposalsError::WrongShape(_) | ProposalsError::Malformed(_))
                ),
                "{text}"
            );
        }
        assert!(matches!(
            Proposals::parse("[[]]"),
            Err(ProposalsError::NotAnObject)
        ));
        assert!(matches!(
            Proposals::parse("\u{FEFF}{\"proposals\": []}"),
            Err(ProposalsError::ByteOrderMark)
        ));
    }

    #[test]
    fn malformed_json_gives_the_line_and_column_in_the_file() {
        let err = Proposals::parse("{\n  \"proposals\": [,]\n}").expect_err("malformed");
        assert!(err.to_string().contains("line 2 column"), "{err}");
    }
}
