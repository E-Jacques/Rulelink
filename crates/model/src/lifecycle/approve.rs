//! `proposed → validated`.

use super::Action;
use crate::{LifecycleError, RuleId, RuleSet};

impl RuleSet {
    /// `proposed` → `validated`.
    ///
    /// # Errors
    /// [`LifecycleError`] if the Rule does not exist or is not `proposed`, or if several Rules
    /// have the Identifier. Nothing changes.
    pub fn approve(&mut self, id: &RuleId) -> Result<(), LifecycleError> {
        self.transition(id, Action::Approve, |_| Ok::<_, LifecycleError>(()))
            .map(drop)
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
        assert_shared_identifier_refused(RuleStatus::Proposed, Action::Approve, |s| {
            s.approve(&id(1))
        });
    }

    #[test]
    fn validates_a_proposed_rule_and_only_that_one() {
        let mut set = set_with(RuleStatus::Proposed);
        assert_eq!(set.approve(&id(1)), Ok(()));
        assert_eq!(status(&set, 1), RuleStatus::Validated);
        assert_eq!(status(&set, 2), RuleStatus::Proposed);
    }

    #[test]
    fn is_refused_unless_proposed() {
        assert_refused_unless_allowed(Action::Approve, |s| s.approve(&id(1)));
    }

    #[test]
    fn is_refused_for_an_unknown_rule() {
        assert_unknown_rule_refused(RuleSet::approve);
    }
}
