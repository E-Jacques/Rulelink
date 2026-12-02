//! `proposed → rejected`: the Identifier is retired by the status alone.

use super::Action;
use crate::{LifecycleError, RuleId, RuleSet};

impl RuleSet {
    /// `proposed` → `rejected`. The Rule stays in the set, so its Identifier is retired.
    ///
    /// # Errors
    /// [`LifecycleError`] if the Rule does not exist or is not `proposed`, or if several Rules
    /// have the Identifier. Nothing changes.
    pub fn reject(&mut self, id: &RuleId) -> Result<(), LifecycleError> {
        self.transition(id, Action::Reject, |_| Ok::<_, LifecycleError>(()))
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
        assert_shared_identifier_refused(RuleStatus::Proposed, Action::Reject, |s| {
            s.reject(&id(1))
        });
    }

    #[test]
    fn rejects_a_proposed_rule_and_keeps_it() {
        let mut set = set_with(RuleStatus::Proposed);
        assert_eq!(set.reject(&id(1)), Ok(()));
        assert_eq!(status(&set, 1), RuleStatus::Rejected);
        assert_eq!(status(&set, 2), RuleStatus::Proposed);
        assert_eq!(set.rules.len(), 2);
    }

    #[test]
    fn is_refused_unless_proposed() {
        assert_refused_unless_allowed(Action::Reject, |s| s.reject(&id(1)));
    }

    #[test]
    fn is_refused_for_an_unknown_rule() {
        assert_unknown_rule_refused(RuleSet::reject);
    }
}
