//! `validated → obsolete`: the Identifier is retired by the status alone.

use super::Action;
use crate::{LifecycleError, RuleId, RuleSet};

impl RuleSet {
    /// `validated` → `obsolete`, optionally recording the Rule that replaces it. The Rule
    /// stays in the set, so its Identifier is retired.
    ///
    /// # Errors
    /// [`LifecycleError`] if the Rule does not exist or is not `validated`, if several Rules
    /// have the Identifier, or if the replacement is the Rule itself or does not exist.
    /// Nothing changes.
    pub fn obsolete(
        &mut self,
        id: &RuleId,
        superseded_by: Option<&RuleId>,
    ) -> Result<(), LifecycleError> {
        let rule = self.transition(id, Action::Obsolete, |set| {
            let Some(replacement) = superseded_by else {
                return Ok(());
            };
            if replacement == id {
                Err(LifecycleError::SelfReplacement(id.clone()))
            } else if matches!(set.find(replacement), Ok(None)) {
                Err(LifecycleError::ReplacementNotFound(replacement.clone()))
            } else {
                Ok(())
            }
        })?;
        rule.superseded_by = superseded_by.cloned();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::{
        assert_refused_unless_allowed, assert_shared_identifier_refused,
        assert_unknown_rule_refused, id, set_with, status,
    };
    use super::*;
    use crate::RuleStatus;

    #[test]
    fn is_refused_for_a_shared_identifier() {
        assert_shared_identifier_refused(RuleStatus::Validated, Action::Obsolete, |s| {
            s.obsolete(&id(1), None)
        });
    }

    #[test]
    fn records_the_replacement() {
        let mut set = set_with(RuleStatus::Validated);
        assert_eq!(set.obsolete(&id(1), Some(&id(2))), Ok(()));
        assert_eq!(status(&set, 1), RuleStatus::Obsolete);
        assert_eq!(set.rules[0].superseded_by, Some(id(2)));
    }

    #[test]
    fn without_replacement_records_none() {
        let mut set = set_with(RuleStatus::Validated);
        assert_eq!(set.obsolete(&id(1), None), Ok(()));
        assert_eq!(set.rules[0].superseded_by, None);
    }

    #[test]
    fn an_unknown_replacement_is_refused_and_changes_nothing() {
        let mut set = set_with(RuleStatus::Validated);
        let before = set.clone();
        assert_eq!(
            set.obsolete(&id(1), Some(&id(9))),
            Err(LifecycleError::ReplacementNotFound(id(9)))
        );
        assert_eq!(set, before);
    }

    #[test]
    fn a_rule_cannot_replace_itself() {
        let mut set = set_with(RuleStatus::Validated);
        let before = set.clone();
        assert_eq!(
            set.obsolete(&id(1), Some(&id(1))),
            Err(LifecycleError::SelfReplacement(id(1)))
        );
        assert_eq!(set, before);
    }

    #[test]
    fn is_refused_unless_validated() {
        assert_refused_unless_allowed(Action::Obsolete, |s| s.obsolete(&id(1), None));
    }

    #[test]
    fn is_refused_for_an_unknown_rule() {
        assert_unknown_rule_refused(|s, id| s.obsolete(id, None));
    }

    #[test]
    fn the_rule_is_checked_before_its_replacement() {
        let mut set = set_with(RuleStatus::Validated);
        set.rules[1].id = id(1);
        assert_eq!(
            set.obsolete(&id(1), Some(&id(9))),
            Err(LifecycleError::SharedIdentifier {
                id: id(1),
                action: Action::Obsolete
            })
        );
        assert_eq!(
            set.obsolete(&id(8), Some(&id(8))),
            Err(LifecycleError::RuleNotFound(id(8)))
        );
    }
}
