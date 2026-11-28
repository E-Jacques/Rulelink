//! Saving one Rule without losing track of the Identifiers.

use crate::{IdPrefix, RetiredIdentifier, Rule, RuleId, RuleSet, RuleStatus};

impl RuleSet {
    /// Adds `rule`, or replaces the Rule with the same Identifier, and keeps `retired` and
    /// `sequences` up to date. Every Storage adapter that saves a single Rule goes through
    /// this, so all of them apply the same checks.
    ///
    /// It cannot tell an intended addition from a replacement: allocate the Identifier of a
    /// new Rule first.
    ///
    /// ```
    /// use rulelink_model::{IdPrefix, RuleDraft, RuleSet};
    ///
    /// let mut set = RuleSet::empty();
    /// let draft = RuleDraft::new("T", "S", &[], None, &[], &[], &[])?;
    /// let id = set.add(&IdPrefix::default(), draft)?;
    /// let mut rule = set.find(&id).cloned().expect("just added");
    /// rule.title = "New title".to_owned();
    /// set.put(rule)?;
    /// assert_eq!(set.rules.len(), 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    /// [`RetiredIdentifier`] for a retired Identifier whose Rule is no longer in the set, or
    /// that would put it back into use as `proposed` or `validated`. Nothing changes then.
    pub fn put(&mut self, rule: Rule) -> Result<(), RetiredIdentifier> {
        let at = self.rules.iter().position(|r| r.id == rule.id);
        let retires = is_retired(rule.status);
        // The status of a stored Rule counts too: a hand edit can drop the entry of `retired`.
        let was_retired = self.retired.contains(&rule.id)
            || self
                .rules
                .iter()
                .any(|r| r.id == rule.id && is_retired(r.status));
        // Only the retired Rule itself, still retired, may be saved under its Identifier.
        if was_retired && (at.is_none() || !retires) {
            return Err(RetiredIdentifier(rule.id));
        }
        if retires {
            self.retire(&rule.id);
        }
        self.record_number(&rule.id);
        match at {
            Some(at) => self.rules[at] = rule,
            None => self.rules.push(rule),
        }
        Ok(())
    }

    /// Raises the sequence of the prefix of `id` to its number, if it has one.
    fn record_number(&mut self, id: &RuleId) {
        let Some((prefix, _)) = id.0.split_once('-') else {
            return;
        };
        let Ok(prefix) = IdPrefix::parse(prefix) else {
            return;
        };
        let Some(number) = prefix.number_of(id) else {
            return;
        };
        let recorded = self
            .sequences
            .entry(prefix.as_str().to_owned())
            .or_default();
        *recorded = number.max(*recorded);
    }
}

/// Whether a Rule in `status` has a Retired identifier.
fn is_retired(status: RuleStatus) -> bool {
    matches!(status, RuleStatus::Obsolete | RuleStatus::Rejected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuleDraft;

    fn rule(id: &str, status: RuleStatus) -> Rule {
        let mut set = RuleSet::empty();
        let draft =
            RuleDraft::new("T", "S", &[], None, &[], &[], &[]).unwrap_or_else(|e| panic!("{e}"));
        let added = set
            .add(&IdPrefix::default(), draft)
            .unwrap_or_else(|e| panic!("{e}"));
        let mut rule = set.find(&added).cloned().expect("added");
        rule.id = RuleId(id.to_owned());
        rule.status = status;
        rule
    }

    #[test]
    fn a_new_rule_is_added_and_its_number_recorded() {
        let mut set = RuleSet::empty();
        assert_eq!(set.put(rule("RULE-007", RuleStatus::Proposed)), Ok(()));
        assert_eq!(set.sequences.get("RULE"), Some(&7));
        assert_eq!(set.rules.len(), 1);
    }

    #[test]
    fn a_rule_is_replaced_and_a_sequence_never_decreases() {
        let mut set = RuleSet::empty();
        set.sequences.insert("RULE".into(), 9);
        for status in [RuleStatus::Proposed, RuleStatus::Validated] {
            assert_eq!(set.put(rule("RULE-002", status)), Ok(()));
        }
        assert_eq!(set.rules.len(), 1);
        assert_eq!(set.rules[0].status, RuleStatus::Validated);
        assert_eq!(set.sequences.get("RULE"), Some(&9));
    }

    #[test]
    fn an_obsolete_or_rejected_rule_retires_its_identifier_once() {
        for status in [RuleStatus::Obsolete, RuleStatus::Rejected] {
            let mut set = RuleSet::empty();
            for _ in 0..2 {
                assert_eq!(set.put(rule("RULE-001", status)), Ok(()));
            }
            assert_eq!(set.retired, [RuleId("RULE-001".into())]);
        }
    }

    #[test]
    fn a_retired_identifier_with_no_rule_left_is_refused_and_nothing_changes() {
        let mut set = RuleSet::empty();
        set.retired.push(RuleId("RULE-007".into()));
        let before = set.clone();
        assert_eq!(
            set.put(rule("RULE-007", RuleStatus::Proposed)),
            Err(RetiredIdentifier(RuleId("RULE-007".into())))
        );
        assert_eq!(set, before);
    }

    #[test]
    fn a_stored_retired_rule_cannot_come_back_into_use() {
        let mut set = RuleSet::empty();
        assert_eq!(set.put(rule("RULE-001", RuleStatus::Rejected)), Ok(()));
        let before = set.clone();
        for status in [RuleStatus::Proposed, RuleStatus::Validated] {
            assert_eq!(
                set.put(rule("RULE-001", status)),
                Err(RetiredIdentifier(RuleId("RULE-001".into())))
            );
            assert_eq!(set, before);
        }
    }

    /// A hand edit or a bad merge can drop the entry of `retired`: the status still says it.
    #[test]
    fn a_stored_retired_rule_missing_from_the_retired_list_cannot_come_back_either() {
        for stored in [RuleStatus::Obsolete, RuleStatus::Rejected] {
            let mut set = RuleSet::empty();
            set.rules.push(rule("RULE-001", stored));
            let before = set.clone();
            assert_eq!(
                set.put(rule("RULE-001", RuleStatus::Proposed)),
                Err(RetiredIdentifier(RuleId("RULE-001".into())))
            );
            assert_eq!(set, before);
            // Saved still retired, it gets its entry back.
            assert_eq!(set.put(rule("RULE-001", stored)), Ok(()));
            assert_eq!(set.retired, [RuleId("RULE-001".into())]);
        }
    }

    #[test]
    fn an_identifier_without_a_number_records_no_sequence() {
        let mut set = RuleSet::empty();
        assert_eq!(set.put(rule("RULE-A1", RuleStatus::Proposed)), Ok(()));
        assert!(set.sequences.is_empty());
    }
}
