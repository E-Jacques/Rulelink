//! Changing the fields of a `proposed` Rule: the [`Action::Edit`] loop of the table, which keeps
//! the status.

use super::Action;
use crate::{EditError, RuleEdit, RuleId, RuleSet};

impl RuleSet {
    /// Replaces the fields `edit` gives on the `proposed` Rule `id`; the others and the
    /// Identifier stay. A list replaces the whole list. Returns whether the Rule changed:
    /// `false` when every value given is the one already stored.
    ///
    /// # Errors
    /// [`EditError::Refused`] if the Rule does not exist or is not `proposed`, or if several
    /// Rules have the Identifier; [`EditError::UnknownRelated`] for a related Rule that is
    /// not in the Source; [`EditError::SelfRelated`] if the Rule is given as related to
    /// itself. Nothing changes.
    pub fn edit(&mut self, id: &RuleId, edit: RuleEdit) -> Result<bool, EditError> {
        let rule = self.transition(id, Action::Edit, |set| {
            let Some(related) = edit.related() else {
                return Ok(());
            };
            if related.contains(id) {
                return Err(EditError::SelfRelated(id.clone()));
            }
            match set.first_unknown(related) {
                Some(unknown) => Err(EditError::UnknownRelated(unknown.clone())),
                None => Ok(()),
            }
        })?;
        let before = rule.clone();
        edit.apply_to(rule);
        Ok(*rule != before)
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::{
        assert_refused_unless_allowed, assert_shared_identifier_refused,
        assert_unknown_rule_refused, id, set_with,
    };
    use super::*;
    use crate::{LifecycleError, RuleStatus, Scope};

    /// The lifecycle refusal inside `err`; any other cause fails the test.
    fn refusal(err: EditError) -> LifecycleError {
        match err {
            EditError::Refused(e) => e,
            other => panic!("expected a refusal, got {other}"),
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn edit(
        title: Option<&str>,
        covered: Option<&[String]>,
        related: Option<&[RuleId]>,
    ) -> RuleEdit {
        RuleEdit::new(title, None, None, None, covered, None, related)
            .unwrap_or_else(|e| panic!("{e}"))
    }

    /// RULE-001 proposed, with every field but `related` set; RULE-002 proposed.
    fn full() -> RuleSet {
        let mut set = set_with(RuleStatus::Proposed);
        let rule = &mut set.rules[0];
        rule.applications = strings(&["billing"]);
        rule.module = Some("VAT".into());
        rule.scope = Some(Scope {
            covered: strings(&["B2B"]),
            excluded: strings(&["Export"]),
        });
        set
    }

    #[test]
    fn each_field_given_is_replaced_and_the_others_stay() {
        let mut set = full();
        let all = RuleEdit::new(
            Some("New"),
            Some("New statement"),
            Some(&strings(&["web", "api"])),
            Some("Tax"),
            Some(&strings(&["B2C"])),
            Some(&strings(&["Refunds"])),
            Some(&[id(2)]),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        set.edit(&id(1), all).unwrap_or_else(|e| panic!("{e}"));
        let rule = &set.rules[0];
        assert_eq!(rule.id, id(1));
        assert_eq!(rule.status, RuleStatus::Proposed);
        assert_eq!(
            (rule.title.as_str(), rule.statement.as_str()),
            ("New", "New statement")
        );
        assert_eq!(rule.applications, strings(&["web", "api"]));
        assert_eq!(rule.module.as_deref(), Some("Tax"));
        assert_eq!(
            rule.scope,
            Some(Scope {
                covered: strings(&["B2C"]),
                excluded: strings(&["Refunds"])
            })
        );
        assert_eq!(rule.related, vec![id(2)]);
    }

    #[test]
    fn an_edit_to_the_stored_values_reports_no_change() {
        let mut set = full();
        let before = set.clone();
        assert_eq!(set.edit(&id(1), edit(Some("T"), None, None)), Ok(false));
        assert_eq!(set.edit(&id(1), edit(Some("New"), None, None)), Ok(true));
        assert_ne!(set, before);
    }

    #[test]
    fn an_empty_edit_changes_nothing() {
        let mut set = full();
        let before = set.clone();
        set.edit(&id(1), RuleEdit::default())
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(set, before);
    }

    #[test]
    fn one_list_of_the_scope_is_replaced_and_the_other_kept() {
        let mut set = full();
        set.edit(&id(1), edit(None, Some(&strings(&["B2C", "B2G"])), None))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            set.rules[0].scope,
            Some(Scope {
                covered: strings(&["B2C", "B2G"]),
                excluded: strings(&["Export"])
            })
        );
    }

    #[test]
    fn a_scope_is_created_when_the_rule_had_none() {
        let mut set = set_with(RuleStatus::Proposed);
        set.edit(&id(1), edit(None, Some(&strings(&["B2B"])), None))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            set.rules[0].scope,
            Some(Scope {
                covered: strings(&["B2B"]),
                excluded: vec![]
            })
        );
    }

    #[test]
    fn only_the_named_rule_changes() {
        let mut set = full();
        let other = set.rules[1].clone();
        set.edit(&id(1), edit(Some("New"), None, None))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(set.rules[1], other);
    }

    #[test]
    fn is_refused_unless_proposed() {
        assert_refused_unless_allowed(Action::Edit, |s| {
            s.edit(&id(1), edit(Some("T"), None, None))
                .map(drop)
                .map_err(refusal)
        });
    }

    #[test]
    fn is_refused_for_a_shared_identifier() {
        assert_shared_identifier_refused(RuleStatus::Proposed, Action::Edit, |s| {
            s.edit(&id(1), edit(Some("T"), None, None))
                .map(drop)
                .map_err(refusal)
        });
    }

    #[test]
    fn is_refused_for_an_unknown_rule() {
        assert_unknown_rule_refused(|s, unknown| {
            s.edit(unknown, edit(Some("T"), None, None))
                .map(drop)
                .map_err(refusal)
        });
    }

    #[test]
    fn an_unknown_or_self_related_rule_is_refused_and_changes_nothing() {
        let mut set = full();
        let before = set.clone();
        assert_eq!(
            set.edit(&id(1), edit(Some("T"), None, Some(&[id(2), id(9)]))),
            Err(EditError::UnknownRelated(id(9)))
        );
        assert_eq!(
            set.edit(&id(1), edit(Some("T"), None, Some(&[id(1)]))),
            Err(EditError::SelfRelated(id(1)))
        );
        assert_eq!(set, before);
    }

    #[test]
    fn the_status_is_checked_before_the_related_rules() {
        let mut set = set_with(RuleStatus::Validated);
        assert_eq!(
            set.edit(&id(1), edit(Some("T"), None, Some(&[id(9)]))),
            Err(EditError::Refused(LifecycleError::TransitionRefused {
                id: id(1),
                status: RuleStatus::Validated,
                required: RuleStatus::Proposed,
                action: Action::Edit,
            }))
        );
    }
}
