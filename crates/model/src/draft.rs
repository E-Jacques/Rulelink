use crate::{DraftError, Origin, Rule, RuleId, RuleStatus, Scope};

/// Longest accepted title, in characters.
pub const TITLE_MAX_CHARS: usize = 120;

/// The user-supplied content of a new Rule, validated and trimmed.
///
/// It has no Identifier and no status: [`RuleSet::add`](crate::RuleSet::add) gives it both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleDraft {
    /// Trimmed, 1 to [`TITLE_MAX_CHARS`] characters.
    title: String,
    /// Trimmed, not empty.
    statement: String,
    /// Applications the Rule applies to, trimmed, without duplicates.
    applications: Vec<String>,
    /// Functional module of the Rule; `None` when not given.
    module: Option<String>,
    /// Cases the Rule covers, trimmed, without duplicates.
    covered: Vec<String>,
    /// Cases the Rule explicitly excludes, trimmed, without duplicates.
    excluded: Vec<String>,
    /// Related Rules, without duplicates. Whether they exist is for the
    /// [`RuleSet`](crate::RuleSet) to say.
    related: Vec<RuleId>,
    /// Where the Rule comes from; `None` unless [`RuleDraft::with_origin`] gave one.
    origin: Option<Origin>,
}

impl RuleDraft {
    /// Validates the values of a new Rule.
    ///
    /// Text is trimmed before it is checked and stored. `module` is `None` when not given.
    ///
    /// # Errors
    /// [`DraftError::Empty`] for an empty title, statement, module or list item,
    /// [`DraftError::ControlCharacter`] for a control character other than a line break or a tab,
    /// [`DraftError::TitleTooLong`] past [`TITLE_MAX_CHARS`], [`DraftError::Duplicate`] for a repeated
    /// list item or related Rule.
    pub fn new(
        title: &str,
        statement: &str,
        applications: &[String],
        module: Option<&str>,
        covered: &[String],
        excluded: &[String],
        related: &[RuleId],
    ) -> Result<Self, DraftError> {
        Ok(Self {
            title: stored_title(title)?,
            statement: stored_text("statement", statement)?,
            applications: unique_items("application", applications)?,
            module: module.map(|m| stored_text("module", m)).transpose()?,
            covered: unique_items("covered case", covered)?,
            excluded: unique_items("excluded case", excluded)?,
            related: unique_ids("related Rule", related)?,
            origin: None,
        })
    }

    /// Records where the Rule comes from. [`Origin::new`] has already checked it.
    #[must_use]
    pub fn with_origin(self, origin: Origin) -> Self {
        Self {
            origin: Some(origin),
            ..self
        }
    }

    /// The title, as it will be stored.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The statement, as it will be stored.
    #[must_use]
    pub fn statement(&self) -> &str {
        &self.statement
    }

    /// The Rules this draft points at, to be checked against the Source before it is added.
    pub(crate) fn related(&self) -> &[RuleId] {
        &self.related
    }

    /// The `proposed` Rule this draft becomes under `id`. Only who allocates `id` calls it:
    /// [`RuleSet::add`](crate::RuleSet::add), or an adapter writing the draft for a Remote.
    #[must_use]
    pub fn into_proposed(self, id: RuleId) -> Rule {
        let scope = (!self.covered.is_empty() || !self.excluded.is_empty()).then_some(Scope {
            covered: self.covered,
            excluded: self.excluded,
        });
        Rule {
            id,
            title: self.title,
            statement: self.statement,
            status: RuleStatus::Proposed,
            applications: self.applications,
            module: self.module,
            scope,
            origin: self.origin,
            related: self.related,
            superseded_by: None,
        }
    }
}

/// The fields to change on a `proposed` Rule, validated and trimmed as in [`RuleDraft`].
///
/// `None` keeps the field as it is; a list replaces the whole list. There is no way to clear
/// a field. [`RuleSet::edit`](crate::RuleSet::edit) applies it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleEdit {
    title: Option<String>,
    statement: Option<String>,
    applications: Option<Vec<String>>,
    module: Option<String>,
    covered: Option<Vec<String>>,
    excluded: Option<Vec<String>>,
    /// Whether they exist, and are not the edited Rule, is for the
    /// [`RuleSet`](crate::RuleSet) to say.
    related: Option<Vec<RuleId>>,
}

impl RuleEdit {
    /// Validates the values to change. `None` keeps the field.
    ///
    /// ```
    /// use rulelink_model::RuleEdit;
    ///
    /// let cases = ["B2B invoices".to_owned(), "B2C invoices".to_owned()];
    /// let edit = RuleEdit::new(Some(" New title "), None, None, None, Some(&cases), None, None);
    /// assert!(edit.is_ok());
    /// ```
    ///
    /// # Errors
    /// As [`RuleDraft::new`], for every value given, and [`DraftError::Empty`] for a list
    /// given empty: an edit cannot clear a field.
    pub fn new(
        title: Option<&str>,
        statement: Option<&str>,
        applications: Option<&[String]>,
        module: Option<&str>,
        covered: Option<&[String]>,
        excluded: Option<&[String]>,
        related: Option<&[RuleId]>,
    ) -> Result<Self, DraftError> {
        Ok(Self {
            title: title.map(stored_title).transpose()?,
            statement: statement.map(|s| stored_text("statement", s)).transpose()?,
            applications: applications
                .map(|a| replacement_list("applications", a, |i| unique_items("application", i)))
                .transpose()?,
            module: module.map(|m| stored_text("module", m)).transpose()?,
            covered: covered
                .map(|c| replacement_list("covered cases", c, |i| unique_items("covered case", i)))
                .transpose()?,
            excluded: excluded
                .map(|e| {
                    replacement_list("excluded cases", e, |i| unique_items("excluded case", i))
                })
                .transpose()?,
            related: related
                .map(|r| replacement_list("related Rules", r, |i| unique_ids("related Rule", i)))
                .transpose()?,
        })
    }
}

impl RuleEdit {
    /// The related Rules to check against the Source before the edit is applied, if given.
    pub(crate) fn related(&self) -> Option<&[RuleId]> {
        self.related.as_deref()
    }

    /// Replaces on `rule` every field this edit gives. The scope keeps the list not given.
    pub(crate) fn apply_to(self, rule: &mut Rule) {
        if let Some(title) = self.title {
            rule.title = title;
        }
        if let Some(statement) = self.statement {
            rule.statement = statement;
        }
        if let Some(applications) = self.applications {
            rule.applications = applications;
        }
        if self.module.is_some() {
            rule.module = self.module;
        }
        if let Some(related) = self.related {
            rule.related = related;
        }
        if self.covered.is_some() || self.excluded.is_some() {
            let kept = rule.scope.take().unwrap_or_default();
            rule.scope = Some(Scope {
                covered: self.covered.unwrap_or(kept.covered),
                excluded: self.excluded.unwrap_or(kept.excluded),
            });
        }
    }
}

/// A list that replaces a stored one: never empty, since an edit cannot clear a field.
fn replacement_list<T, U>(
    field: &'static str,
    raw: &[T],
    validate: impl FnOnce(&[T]) -> Result<Vec<U>, DraftError>,
) -> Result<Vec<U>, DraftError> {
    if raw.is_empty() {
        return Err(DraftError::Empty { field });
    }
    validate(raw)
}

/// The title a Rule stores for `raw`: as [`stored_text`], then at most [`TITLE_MAX_CHARS`].
fn stored_title(raw: &str) -> Result<String, DraftError> {
    let title = stored_text("title", raw)?;
    let len = title.chars().count();
    if len > TITLE_MAX_CHARS {
        return Err(DraftError::TitleTooLong {
            len,
            max: TITLE_MAX_CHARS,
        });
    }
    Ok(title)
}

/// The text a Rule stores for `raw`: Windows line breaks become line feeds, then it is
/// trimmed. Every text value of a Rule goes through here, whatever command supplies it.
///
/// # Errors
/// [`DraftError::ControlCharacter`] for a control character other than `\n` and `\t` (a
/// lone `\r` included), [`DraftError::Empty`] if nothing is left after trimming.
pub(crate) fn stored_text(field: &'static str, raw: &str) -> Result<String, DraftError> {
    let text = raw.replace("\r\n", "\n");
    if let Some(found) = text
        .chars()
        .find(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(DraftError::ControlCharacter { field, found });
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        Err(DraftError::Empty { field })
    } else {
        Ok(trimmed.to_owned())
    }
}

fn unique_items(field: &'static str, raw: &[String]) -> Result<Vec<String>, DraftError> {
    let mut items: Vec<String> = Vec::with_capacity(raw.len());
    for item in raw {
        let item = stored_text(field, item)?;
        if items.contains(&item) {
            return Err(DraftError::Duplicate { field, value: item });
        }
        items.push(item);
    }
    Ok(items)
}

fn unique_ids(field: &'static str, raw: &[RuleId]) -> Result<Vec<RuleId>, DraftError> {
    let mut ids: Vec<RuleId> = Vec::with_capacity(raw.len());
    for id in raw {
        if ids.contains(id) {
            return Err(DraftError::Duplicate {
                field,
                value: id.0.clone(),
            });
        }
        ids.push(id.clone());
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(title: &str, statement: &str) -> Result<RuleDraft, DraftError> {
        RuleDraft::new(title, statement, &[], None, &[], &[], &[])
    }

    #[test]
    fn text_is_trimmed() {
        let d = draft("  Title \n", " Statement ").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            (d.title.as_str(), d.statement.as_str()),
            ("Title", "Statement")
        );
    }

    #[test]
    fn blank_title_and_statement_are_refused() {
        assert_eq!(draft(" ", "S"), Err(DraftError::Empty { field: "title" }));
        assert_eq!(
            draft("T", "\t"),
            Err(DraftError::Empty { field: "statement" })
        );
    }

    #[test]
    fn title_length_is_counted_in_characters_after_trimming() {
        let ok = format!(" {} ", "é".repeat(TITLE_MAX_CHARS));
        assert!(draft(&ok, "S").is_ok());
        let long = "é".repeat(TITLE_MAX_CHARS + 1);
        assert_eq!(
            draft(&long, "S"),
            Err(DraftError::TitleTooLong { len: 121, max: 120 })
        );
    }

    #[test]
    fn blank_list_items_and_module_are_refused() {
        let blank = vec![" ".to_owned()];
        assert!(RuleDraft::new("T", "S", &blank, None, &[], &[], &[]).is_err());
        assert!(RuleDraft::new("T", "S", &[], None, &blank, &[], &[]).is_err());
        assert!(RuleDraft::new("T", "S", &[], None, &[], &blank, &[]).is_err());
        assert!(RuleDraft::new("T", "S", &[], Some(""), &[], &[], &[]).is_err());
    }

    #[test]
    fn duplicate_items_are_refused_after_trimming() {
        let dup = vec!["a".to_owned(), " a".to_owned()];
        assert_eq!(
            RuleDraft::new("T", "S", &dup, None, &[], &[], &[]),
            Err(DraftError::Duplicate {
                field: "application",
                value: "a".into()
            })
        );
    }

    #[test]
    fn scope_is_absent_unless_a_case_is_given() {
        let none = draft("T", "S").unwrap_or_else(|e| panic!("{e}"));
        assert!(
            none.into_proposed(RuleId("RULE-001".into()))
                .scope
                .is_none()
        );
        let cases = vec!["x".to_owned()];
        let some =
            RuleDraft::new("T", "S", &[], None, &cases, &[], &[]).unwrap_or_else(|e| panic!("{e}"));
        let rule = some.into_proposed(RuleId("RULE-001".into()));
        assert_eq!(rule.scope.map(|s| s.covered), Some(cases));
        assert_eq!(rule.status, RuleStatus::Proposed);
    }

    #[test]
    fn control_characters_other_than_line_feed_and_tab_are_refused_naming_the_field() {
        for (title, statement, field, found) in [
            ("T\u{1b}[2J", "S", "title", '\u{1b}'),
            ("T", "Bell \u{7}", "statement", '\u{7}'),
            ("T", "Lone \r return", "statement", '\r'),
            ("T", "C1 \u{85}", "statement", '\u{85}'),
            ("T", "Delete \u{7f}", "statement", '\u{7f}'),
        ] {
            assert_eq!(
                draft(title, statement),
                Err(DraftError::ControlCharacter { field, found }),
                "{statement:?}"
            );
        }
        let in_list = vec!["a\u{0}".to_owned()];
        assert_eq!(
            RuleDraft::new("T", "S", &[], None, &in_list, &[], &[]),
            Err(DraftError::ControlCharacter {
                field: "covered case",
                found: '\u{0}'
            })
        );
        assert!(RuleDraft::new("T", "S", &[], Some("M\u{1}"), &[], &[], &[]).is_err());
    }

    #[test]
    fn a_control_character_is_shown_as_its_code_point() {
        let err = DraftError::ControlCharacter {
            field: "title",
            found: '\u{1b}',
        };
        assert_eq!(
            err.to_string(),
            "title holds the control character U+001B: only line breaks and tabs are allowed"
        );
    }

    #[test]
    fn line_feeds_and_tabs_are_kept_and_windows_line_breaks_become_line_feeds() {
        let d = draft("T", "One\r\nTwo\tThree\nFour").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(d.statement, "One\nTwo\tThree\nFour");
    }

    #[test]
    fn a_draft_has_no_origin_until_one_is_given() {
        let plain = draft("T", "S").unwrap_or_else(|e| panic!("{e}"));
        let id = RuleId("RULE-001".into());
        assert_eq!(plain.clone().into_proposed(id.clone()).origin, None);
        let origin = Origin::new("jira", Some("FAC-1"), None).unwrap_or_else(|e| panic!("{e}"));
        let rule = plain.with_origin(origin.clone()).into_proposed(id);
        assert_eq!(rule.origin, Some(origin));
    }

    #[test]
    fn an_edit_validates_each_value_given_as_a_draft_does() {
        let long = "x".repeat(TITLE_MAX_CHARS + 1);
        for (edit, expected) in [
            (
                RuleEdit::new(Some(" "), None, None, None, None, None, None),
                DraftError::Empty { field: "title" },
            ),
            (
                RuleEdit::new(Some(&long), None, None, None, None, None, None),
                DraftError::TitleTooLong { len: 121, max: 120 },
            ),
            (
                RuleEdit::new(None, Some("Bell \u{7}"), None, None, None, None, None),
                DraftError::ControlCharacter {
                    field: "statement",
                    found: '\u{7}',
                },
            ),
        ] {
            assert_eq!(edit, Err(expected));
        }
    }

    #[test]
    fn an_edit_validates_lists_and_the_module_as_a_draft_does() {
        let dup = vec!["a".to_owned(), " a".to_owned()];
        let blank = vec![" ".to_owned()];
        for (edit, expected) in [
            (
                RuleEdit::new(None, None, Some(&dup), None, None, None, None),
                DraftError::Duplicate {
                    field: "application",
                    value: "a".into(),
                },
            ),
            (
                RuleEdit::new(None, None, None, Some(""), None, None, None),
                DraftError::Empty { field: "module" },
            ),
            (
                RuleEdit::new(None, None, None, None, Some(&blank), None, None),
                DraftError::Empty {
                    field: "covered case",
                },
            ),
            (
                RuleEdit::new(None, None, None, None, None, Some(&blank), None),
                DraftError::Empty {
                    field: "excluded case",
                },
            ),
        ] {
            assert_eq!(edit, Err(expected));
        }
        let none: [String; 0] = [];
        assert_eq!(
            RuleEdit::new(None, None, None, None, Some(&none), None, None),
            Err(DraftError::Empty {
                field: "covered cases"
            })
        );
        assert!(RuleEdit::new(None, None, None, None, None, None, Some(&[])).is_err());
        let same = [RuleId("RULE-001".into()), RuleId("RULE-001".into())];
        assert!(RuleEdit::new(None, None, None, None, None, None, Some(&same)).is_err());
    }

    #[test]
    fn an_edit_stores_values_as_a_draft_does_and_keeps_what_is_not_given() {
        let edit = RuleEdit::new(Some(" T "), Some("A\r\nB"), None, None, None, None, None)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(edit.title.as_deref(), Some("T"));
        assert_eq!(edit.statement.as_deref(), Some("A\nB"));
        assert_eq!((edit.applications, edit.module), (None, None));
    }

    #[test]
    fn a_repeated_related_rule_is_refused_naming_it() {
        let related = [RuleId("RULE-001".into()), RuleId("RULE-001".into())];
        assert_eq!(
            RuleDraft::new("T", "S", &[], None, &[], &[], &related),
            Err(DraftError::Duplicate {
                field: "related Rule",
                value: "RULE-001".into()
            })
        );
    }
}
