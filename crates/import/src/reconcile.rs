//! What becomes of each proposal: a new `proposed` Rule, or skipped as already known.

use std::collections::HashMap;

use rulelink_model::{AddError, IdPrefix, RuleId, RuleSet, StatementKey};

use crate::Proposals;
use crate::proposals::Labelled;

/// What happened to one proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// What output names the proposal by: `proposal 2`, `FAC-12`.
    pub label: String,
    /// Its title, as stored or as it would have been.
    pub title: String,
    /// Created or skipped.
    pub result: Imported,
}

/// Whether a proposal became a Rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Imported {
    /// A `proposed` Rule was created under this new Identifier.
    Created(RuleId),
    /// Nothing was created: the statement is already known.
    Skipped(SameStatement),
}

impl Outcome {
    /// Whether the proposal became a new Rule.
    #[must_use]
    pub fn is_created(&self) -> bool {
        matches!(self.result, Imported::Created(_))
    }
}

/// Where a skipped proposal's statement is already found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SameStatement {
    /// A Rule of the Source, in any status.
    Rule(RuleId),
    /// An earlier proposal of the same import.
    Proposal {
        /// Its label, such as `proposal 1` or `FAC-11`.
        label: String,
        /// Its title, to tell it apart from proposals that share its label.
        title: String,
    },
}

/// Adds each proposal to `set` as a `proposed` Rule under a newly allocated Identifier of
/// `prefix`, unless its statement is that of a Rule of `set` (in any status) or of an earlier
/// proposal. Statements compare as [`StatementKey`]s. Returns one [`Outcome`] per proposal,
/// in file order.
///
/// ```
/// use rulelink_import::{Imported, Proposals, SameStatement, import};
/// use rulelink_model::{IdPrefix, RuleSet};
///
/// let text = r#"{"proposals": [
///     {"title": "One", "statement": "Every invoice has a number."},
///     {"title": "Again", "statement": "every INVOICE has a number."}
/// ]}"#;
/// let mut set = RuleSet::empty();
/// let outcomes = import(&mut set, &IdPrefix::default(), Proposals::parse(text).unwrap()).unwrap();
/// assert!(matches!(outcomes[0].result, Imported::Created(_)));
/// assert!(matches!(&outcomes[1].result, Imported::Skipped(SameStatement::Proposal { label, .. }) if label == "proposal 1"));
/// assert_eq!(set.rules.len(), 1);
/// ```
///
/// # Errors
/// [`AddError::IdentifierSpaceExhausted`] if no Identifier is left; `set` is then unchanged.
pub fn import(
    set: &mut RuleSet,
    prefix: &IdPrefix,
    proposals: Proposals,
) -> Result<Vec<Outcome>, AddError> {
    // Work on a copy: a failure part-way leaves `set` as it was.
    let mut next = set.clone();
    let mut known: HashMap<StatementKey, SameStatement> = HashMap::new();
    for rule in set.select(None, None) {
        known
            .entry(StatementKey::of(&rule.statement))
            .or_insert_with(|| SameStatement::Rule(rule.id.clone()));
    }
    let mut outcomes = Vec::with_capacity(proposals.len());
    for Labelled { label, draft } in proposals.0 {
        let title = draft.title().to_owned();
        let key = StatementKey::of(draft.statement());
        let result = if let Some(same) = known.get(&key) {
            Imported::Skipped(same.clone())
        } else {
            known.insert(
                key,
                SameStatement::Proposal {
                    label: label.clone(),
                    title: title.clone(),
                },
            );
            Imported::Created(next.add(prefix, draft)?)
        };
        outcomes.push(Outcome {
            label,
            title,
            result,
        });
    }
    *set = next;
    Ok(outcomes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rulelink_model::{RuleDraft, RuleStatus};

    fn proposals(statements: &[&str]) -> Proposals {
        let items: Vec<String> = statements
            .iter()
            .map(|s| format!(r#"{{"title": "T", "statement": "{s}"}}"#))
            .collect();
        Proposals::parse(&format!("{{\"proposals\": [{}]}}", items.join(",")))
            .unwrap_or_else(|e| panic!("{e}"))
    }

    fn with_rule(statement: &str, status: RuleStatus) -> RuleSet {
        let mut set = RuleSet::empty();
        let draft = RuleDraft::new("Old", statement, &[], None, &[], &[], &[])
            .unwrap_or_else(|e| panic!("{e}"));
        set.add(&IdPrefix::default(), draft)
            .unwrap_or_else(|e| panic!("{e}"));
        set.rules[0].status = status;
        set
    }

    fn results(set: &mut RuleSet, statements: &[&str]) -> Vec<Imported> {
        import(set, &IdPrefix::default(), proposals(statements))
            .unwrap_or_else(|e| panic!("{e}"))
            .into_iter()
            .map(|o| o.result)
            .collect()
    }

    fn id(raw: &str) -> RuleId {
        RuleId(raw.into())
    }

    #[test]
    fn new_statements_are_created_as_proposed_in_file_order() {
        let mut set = RuleSet::empty();
        assert_eq!(
            results(&mut set, &["A.", "B."]),
            [
                Imported::Created(id("RULE-001")),
                Imported::Created(id("RULE-002"))
            ]
        );
        assert!(set.rules.iter().all(|r| r.status == RuleStatus::Proposed));
    }

    #[test]
    fn a_statement_of_any_rule_is_skipped_even_a_rejected_one() {
        for status in RuleStatus::ALL {
            let mut set = with_rule("Énoncé refusé.", status);
            assert_eq!(
                results(&mut set, &["enonce  REFUSE."]),
                [Imported::Skipped(SameStatement::Rule(id("RULE-001")))],
                "{status}"
            );
            assert_eq!(set.rules.len(), 1);
        }
    }

    #[test]
    fn a_statement_repeated_in_the_file_is_skipped_naming_the_first_proposal() {
        let mut set = RuleSet::empty();
        assert_eq!(
            results(&mut set, &["A.", "B.", "a."]),
            [
                Imported::Created(id("RULE-001")),
                Imported::Created(id("RULE-002")),
                Imported::Skipped(SameStatement::Proposal {
                    label: "proposal 1".to_owned(),
                    title: "T".to_owned()
                })
            ]
        );
    }

    #[test]
    fn a_failure_part_way_leaves_the_set_unchanged() {
        let mut set = RuleSet::empty();
        set.sequences.insert("RULE".into(), u64::MAX - 1);
        let before = set.clone();
        let outcome = import(&mut set, &IdPrefix::default(), proposals(&["A.", "B."]));
        assert_eq!(
            outcome,
            Err(AddError::IdentifierSpaceExhausted("RULE".into()))
        );
        assert_eq!(set, before);
    }
}
