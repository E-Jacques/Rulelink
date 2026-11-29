//! What an Identifier names in a Rule set. A file edited by hand or badly merged can give one
//! Identifier to several Rules, or retire it without any Rule. A command that changes or shows
//! the Rule of an Identifier singles it out here, so it never picks one of several Rules.

use crate::{Rule, RuleId, RuleSet, SharedIdentifier};

/// How an Identifier that a Rule set knows stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// The one Rule that has it.
    Stored(Box<Rule>),
    /// It is a Retired identifier, and no Rule has it any more.
    RetiredWithoutRule,
}

impl Standing {
    /// Whether the Identifier is retired: its Rule is `obsolete` or `rejected`, or no Rule has
    /// it any more. A `proposed` or `validated` Rule wrongly listed as retired answers by its
    /// status; `check` reports that list as `RL102`.
    ///
    /// ```
    /// use rulelink_model::Standing;
    ///
    /// assert!(Standing::RetiredWithoutRule.is_retired());
    /// ```
    #[must_use]
    pub fn is_retired(&self) -> bool {
        match self {
            Self::Stored(rule) => rule.status.retires_identifier(),
            Self::RetiredWithoutRule => true,
        }
    }
}

impl RuleSet {
    /// How `id` stands, or `None` if the set does not know it.
    ///
    /// ```
    /// use rulelink_model::{RuleId, RuleSet, Standing};
    ///
    /// let id = RuleId("RULE-001".to_owned());
    /// let mut set = RuleSet::empty();
    /// assert_eq!(set.standing(&id), Ok(None));
    /// set.retired.push(id.clone());
    /// assert_eq!(set.standing(&id), Ok(Some(Standing::RetiredWithoutRule)));
    /// ```
    ///
    /// # Errors
    /// [`SharedIdentifier`] if several Rules have `id`: none of them is the Rule it names.
    pub fn standing(&self, id: &RuleId) -> Result<Option<Standing>, SharedIdentifier> {
        Ok(match self.only(id)? {
            Some(at) => Some(Standing::Stored(Box::new(self.rules[at].clone()))),
            None => self
                .retired
                .contains(id)
                .then_some(Standing::RetiredWithoutRule),
        })
    }

    /// The index of the one Rule that has `id`, or `None` if no Rule has it.
    pub(crate) fn only(&self, id: &RuleId) -> Result<Option<usize>, SharedIdentifier> {
        let mut held = self
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| &rule.id == id);
        let first = held.next().map(|(at, _)| at);
        if held.next().is_some() {
            Err(SharedIdentifier(id.clone()))
        } else {
            Ok(first)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IdPrefix, RuleDraft, RuleStatus};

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
        assert_eq!(several.only(&id), Err(SharedIdentifier(id.clone())));
        assert_eq!(several.standing(&id), Err(SharedIdentifier(id)));
    }

    #[test]
    fn a_stored_rule_stands_by_its_status_even_when_listed_as_retired() {
        let (mut set, id) = holding(1);
        set.retired.push(id.clone());
        let standing = set.standing(&id).unwrap_or_else(|e| panic!("{e}"));
        let Some(Standing::Stored(rule)) = standing else {
            panic!("expected the stored Rule, got {standing:?}");
        };
        assert_eq!(rule.status, RuleStatus::Proposed);
        assert!(!Standing::Stored(rule).is_retired());
    }

    #[test]
    fn a_retired_identifier_without_a_rule_is_still_known() {
        let (mut set, id) = holding(0);
        assert_eq!(set.standing(&id), Ok(None));
        set.retired.push(id.clone());
        assert_eq!(set.standing(&id), Ok(Some(Standing::RetiredWithoutRule)));
    }
}
