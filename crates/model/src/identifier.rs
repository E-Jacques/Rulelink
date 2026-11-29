//! What an Identifier names in a Rule set. A file edited by hand or badly merged can give one
//! Identifier to several Rules, or retire it without any Rule. An operation that changes the
//! Rule of an Identifier singles it out here.

use crate::{RuleId, RuleSet, RuleStatus};

/// How an Identifier that a Rule set knows stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// A Rule has it, in this status.
    Stored(RuleStatus),
    /// It is a Retired identifier, and no Rule has it any more.
    RetiredWithoutRule,
}

/// Several Rules have the Identifier, so none of them can be singled out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SeveralRules;

impl RuleSet {
    /// How `id` stands, or `None` if the set does not know it. If several Rules have it, the
    /// first one answers: use this to report, never to choose the Rule to change.
    ///
    /// ```
    /// use rulelink_model::{RuleId, RuleSet, Standing};
    ///
    /// let id = RuleId("RULE-001".to_owned());
    /// let mut set = RuleSet::empty();
    /// assert_eq!(set.standing(&id), None);
    /// set.retired.push(id.clone());
    /// assert_eq!(set.standing(&id), Some(Standing::RetiredWithoutRule));
    /// ```
    #[must_use]
    pub fn standing(&self, id: &RuleId) -> Option<Standing> {
        match self.find(id) {
            Some(rule) => Some(Standing::Stored(rule.status)),
            None => self
                .retired
                .contains(id)
                .then_some(Standing::RetiredWithoutRule),
        }
    }

    /// The index of the one Rule that has `id`, or `None` if no Rule has it.
    pub(crate) fn only(&self, id: &RuleId) -> Result<Option<usize>, SeveralRules> {
        let mut held = self
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| &rule.id == id);
        let first = held.next().map(|(at, _)| at);
        if held.next().is_some() {
            Err(SeveralRules)
        } else {
            Ok(first)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IdPrefix, RuleDraft};

    /// A set holding `copies` Rules that all have the returned Identifier.
    fn holding(copies: usize) -> (RuleSet, RuleId) {
        let mut set = RuleSet::empty();
        let draft =
            RuleDraft::new("T", "S", &[], None, &[], &[], &[]).unwrap_or_else(|e| panic!("{e}"));
        let id = set
            .add(&IdPrefix::default(), draft)
            .unwrap_or_else(|e| panic!("{e}"));
        let rule = set.rules.remove(0);
        set.rules.extend(std::iter::repeat_n(rule, copies));
        (set, id)
    }

    #[test]
    fn only_singles_out_no_rule_or_one() {
        let (none, id) = holding(0);
        assert_eq!(none.only(&id), Ok(None));
        let (one, id) = holding(1);
        assert_eq!(one.only(&id), Ok(Some(0)));
    }

    #[test]
    fn only_refuses_to_choose_between_several_rules() {
        let (several, id) = holding(2);
        assert_eq!(several.only(&id), Err(SeveralRules));
    }

    #[test]
    fn a_stored_rule_stands_by_its_status_even_when_listed_as_retired() {
        let (mut set, id) = holding(1);
        set.retired.push(id.clone());
        assert_eq!(
            set.standing(&id),
            Some(Standing::Stored(RuleStatus::Proposed))
        );
    }

    #[test]
    fn a_retired_identifier_without_a_rule_is_still_known() {
        let (mut set, id) = holding(0);
        assert_eq!(set.standing(&id), None);
        set.retired.push(id.clone());
        assert_eq!(set.standing(&id), Some(Standing::RetiredWithoutRule));
    }
}
