//! `proposed → validated`.

use crate::{LifecycleError, RuleId, RuleSet, RuleStatus};

impl RuleSet {
    /// `proposed` → `validated`.
    ///
    /// # Errors
    /// [`LifecycleError`] if the Rule does not exist or is not `proposed`, if several Rules
    /// have the Identifier, or if it is listed as retired. Nothing changes.
    pub fn approve(&mut self, id: &RuleId) -> Result<(), LifecycleError> {
        let at = self.position(id, "approve", RuleStatus::Proposed)?;
        // Validating it would put a Retired identifier back into use.
        if self.retired.contains(id) {
            return Err(LifecycleError::ListedAsRetired(id.clone()));
        }
        self.rules[at].status = RuleStatus::Validated;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::{
        assert_refused_unless, assert_shared_identifier_refused, assert_unknown_rule_refused, id,
        set_with, status,
    };
    use super::*;

    #[test]
    fn is_refused_for_a_shared_identifier() {
        assert_shared_identifier_refused(RuleStatus::Proposed, "approve", |s| s.approve(&id(1)));
    }

    #[test]
    fn is_refused_for_an_identifier_listed_as_retired() {
        let mut set = set_with(RuleStatus::Proposed);
        set.retired.push(id(1));
        let before = set.clone();
        assert_eq!(
            set.approve(&id(1)),
            Err(LifecycleError::ListedAsRetired(id(1)))
        );
        assert_eq!(set, before);
    }

    #[test]
    fn validates_a_proposed_rule_and_only_that_one() {
        let mut set = set_with(RuleStatus::Proposed);
        assert_eq!(set.approve(&id(1)), Ok(()));
        assert_eq!(status(&set, 1), RuleStatus::Validated);
        assert_eq!(status(&set, 2), RuleStatus::Proposed);
    }

    #[test]
    fn does_not_retire_the_identifier() {
        let mut set = set_with(RuleStatus::Proposed);
        set.approve(&id(1)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(set.retired, Vec::<RuleId>::new());
    }

    #[test]
    fn is_refused_unless_proposed() {
        assert_refused_unless(RuleStatus::Proposed, "approve", |s| s.approve(&id(1)));
    }

    #[test]
    fn is_refused_for_an_unknown_rule() {
        assert_unknown_rule_refused(RuleSet::approve);
    }
}
