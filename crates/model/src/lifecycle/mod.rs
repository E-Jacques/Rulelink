//! Rule lifecycle: a state machine over [`RuleStatus`], written as one transition table,
//! [`RuleStatus::after`]. One file per [`Action`]; the lookup they share lives here.
//!
//! Each operation checks the Rule and its status, then what needs the whole [`RuleSet`], and
//! only then moves the Rule through the table, so a refusal leaves the set untouched.

mod approve;
mod edit;
mod obsolete;
mod reject;

use crate::{LifecycleError, Rule, RuleId, RuleSet, RuleStatus, SharedIdentifier};

/// What a person asks the lifecycle to do with a Rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// `rules approve`.
    Approve,
    /// `rules reject`.
    Reject,
    /// `rules obsolete`.
    Obsolete,
    /// `rules edit`: changes the fields, not the status.
    Edit,
}

impl Action {
    /// The only status [`RuleStatus::after`] accepts this action from. The MVP table has one
    /// per action; a second one (such as editing a `validated` Rule) changes this method and
    /// [`LifecycleError::TransitionRefused`](crate::LifecycleError::TransitionRefused).
    ///
    /// ```
    /// use rulelink_model::{Action, RuleStatus};
    ///
    /// assert_eq!(Action::Obsolete.required(), RuleStatus::Validated);
    /// ```
    ///
    /// # Panics
    /// Never: the table has one starting status for each action, which a test checks.
    #[must_use]
    pub fn required(self) -> RuleStatus {
        RuleStatus::ALL
            .into_iter()
            .find(|status| status.after(self).is_some())
            .expect("the transition table has a starting status for every action")
    }
}

impl std::fmt::Display for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::Obsolete => "obsolete",
            Self::Edit => "edit",
        })
    }
}

impl RuleStatus {
    /// The status a Rule has after `action`, or `None` if the lifecycle does not allow it.
    /// The whole lifecycle is this table.
    ///
    /// ```
    /// use rulelink_model::{Action, RuleStatus};
    ///
    /// assert_eq!(RuleStatus::Proposed.after(Action::Approve), Some(RuleStatus::Validated));
    /// assert_eq!(RuleStatus::Validated.after(Action::Edit), None);
    /// ```
    #[must_use]
    pub fn after(self, action: Action) -> Option<Self> {
        use Action::{Approve, Edit, Obsolete, Reject};
        match (self, action) {
            (Self::Proposed, Approve) => Some(Self::Validated),
            (Self::Proposed, Reject) => Some(Self::Rejected),
            (Self::Proposed, Edit) => Some(Self::Proposed),
            (Self::Validated, Obsolete) => Some(Self::Obsolete),
            _ => None,
        }
    }
}

impl RuleSet {
    /// The one Rule that has `id`, or `None` if no Rule has it.
    ///
    /// # Errors
    /// [`SharedIdentifier`] if several Rules have `id`: none of them is the Rule it names.
    pub fn find(&self, id: &RuleId) -> Result<Option<&Rule>, SharedIdentifier> {
        Ok(self.index_of(id)?.map(|at| &self.rules[at]))
    }

    /// [`find`](Self::find), to change the Rule.
    ///
    /// # Errors
    /// [`SharedIdentifier`] if several Rules have `id`.
    pub fn find_mut(&mut self, id: &RuleId) -> Result<Option<&mut Rule>, SharedIdentifier> {
        Ok(self.index_of(id)?.map(|at| &mut self.rules[at]))
    }

    /// Where the one Rule that has `id` sits in `rules`: the lookup behind [`find`](Self::find)
    /// and [`find_mut`](Self::find_mut).
    pub(crate) fn index_of(&self, id: &RuleId) -> Result<Option<usize>, SharedIdentifier> {
        let mut held = self.rules.iter().enumerate().filter(|(_, r)| &r.id == id);
        let first = held.next().map(|(at, _)| at);
        if held.next().is_some() {
            Err(SharedIdentifier(id.clone()))
        } else {
            Ok(first)
        }
    }

    /// Moves the Rule `id` through the table by `action`, and returns it for the changes that
    /// come with the action. The Rule and its status are checked first, then `check` on the
    /// rest of the set; nothing changes until both pass.
    fn transition<E: From<LifecycleError>>(
        &mut self,
        id: &RuleId,
        action: Action,
        check: impl FnOnce(&Self) -> Result<(), E>,
    ) -> Result<&mut Rule, E> {
        let (at, to) = self.next_status(id, action)?;
        check(self)?;
        let rule = &mut self.rules[at];
        rule.status = to;
        Ok(rule)
    }

    /// Where the one Rule `id` sits, and the status it would have after `action`.
    fn next_status(
        &self,
        id: &RuleId,
        action: Action,
    ) -> Result<(usize, RuleStatus), LifecycleError> {
        let at = self
            .index_of(id)
            .map_err(|_| LifecycleError::SharedIdentifier {
                id: id.clone(),
                action,
            })?
            .ok_or_else(|| LifecycleError::RuleNotFound(id.clone()))?;
        let status = self.rules[at].status;
        let to = status
            .after(action)
            .ok_or_else(|| LifecycleError::TransitionRefused {
                id: id.clone(),
                status,
                required: action.required(),
                action,
            })?;
        Ok((at, to))
    }
}

#[cfg(test)]
mod table {
    use super::*;

    const ACTIONS: [Action; 4] = [
        Action::Approve,
        Action::Reject,
        Action::Obsolete,
        Action::Edit,
    ];

    /// Fails to compile when an `Action` is added, until it is listed in [`ACTIONS`].
    #[allow(dead_code)]
    fn every_action_is_listed(action: Action) {
        match action {
            Action::Approve | Action::Reject | Action::Obsolete | Action::Edit => {}
        }
    }

    #[test]
    fn each_action_starts_from_exactly_one_status() {
        for action in ACTIONS {
            let from: Vec<RuleStatus> = RuleStatus::ALL
                .into_iter()
                .filter(|status| status.after(action).is_some())
                .collect();
            assert_eq!(from, [action.required()], "{action}");
        }
    }

    #[test]
    fn rejected_and_obsolete_are_final_and_retire_the_identifier() {
        for status in RuleStatus::ALL {
            let is_final = ACTIONS.iter().all(|a| status.after(*a).is_none());
            assert_eq!(is_final, status.retires_identifier(), "{status}");
        }
    }

    #[test]
    fn find_singles_out_no_rule_or_one_and_refuses_to_choose_between_several() {
        let mut set = super::support::set_with(RuleStatus::Proposed);
        let (one, unknown) = (super::support::id(1), super::support::id(9));
        assert_eq!(set.find(&unknown), Ok(None));
        assert_eq!(set.find(&one).ok().flatten().map(|r| &r.id), Some(&one));
        set.rules[1].id = one.clone();
        assert_eq!(set.find(&one), Err(SharedIdentifier(one.clone())));
        assert_eq!(
            set.find_mut(&one).map(|r| r.is_some()),
            Err(SharedIdentifier(one))
        );
    }

    #[test]
    fn edit_keeps_the_status() {
        assert_eq!(
            RuleStatus::Proposed.after(Action::Edit),
            Some(RuleStatus::Proposed)
        );
    }
}

/// Fixtures shared by the tests of the transitions.
#[cfg(test)]
mod support {
    use super::Action;
    use crate::{IdPrefix, LifecycleError, RuleDraft, RuleId, RuleSet, RuleStatus};

    pub(super) fn id(n: u32) -> RuleId {
        RuleId(format!("RULE-{n:03}"))
    }

    /// A set holding RULE-001 (in `status`) and RULE-002 (proposed).
    pub(super) fn set_with(status: RuleStatus) -> RuleSet {
        let mut set = RuleSet::empty();
        for _ in 0..2 {
            let draft = RuleDraft::new("T", "S", &[], None, &[], &[], &[])
                .unwrap_or_else(|e| panic!("{e}"));
            set.add(&IdPrefix::default(), draft)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        set.rules[0].status = status;
        set
    }

    pub(super) fn status(set: &RuleSet, n: u32) -> RuleStatus {
        set.find(&id(n))
            .ok()
            .flatten()
            .map(|r| r.status)
            .expect("rule present")
    }

    /// Asserts that `run` (doing `action`) on RULE-001 in every status the table refuses is
    /// refused with a `TransitionRefused` naming `action`, and changes nothing.
    pub(super) fn assert_refused_unless_allowed(
        action: Action,
        run: impl Fn(&mut RuleSet) -> Result<(), LifecycleError>,
    ) {
        let allowed = action.required();
        for from in RuleStatus::ALL {
            if from == allowed {
                continue;
            }
            let mut set = set_with(from);
            let before = set.clone();
            assert_eq!(
                run(&mut set),
                Err(LifecycleError::TransitionRefused {
                    id: id(1),
                    status: from,
                    required: allowed,
                    action,
                })
            );
            assert_eq!(set, before, "{action} from {from} changed the set");
        }
    }

    /// Asserts that `run` on RULE-001 (in `from`) is refused when another Rule has the same
    /// Identifier, and changes nothing.
    pub(super) fn assert_shared_identifier_refused(
        from: RuleStatus,
        action: Action,
        run: impl Fn(&mut RuleSet) -> Result<(), LifecycleError>,
    ) {
        let mut set = set_with(from);
        set.rules[1].id = id(1);
        let before = set.clone();
        assert_eq!(
            run(&mut set),
            Err(LifecycleError::SharedIdentifier { id: id(1), action })
        );
        assert_eq!(set, before, "{action} changed the set");
    }

    /// Asserts that `run` on an unknown Rule is refused and changes nothing.
    pub(super) fn assert_unknown_rule_refused(
        run: impl Fn(&mut RuleSet, &RuleId) -> Result<(), LifecycleError>,
    ) {
        let mut set = set_with(RuleStatus::Proposed);
        let before = set.clone();
        assert_eq!(
            run(&mut set, &id(9)),
            Err(LifecycleError::RuleNotFound(id(9)))
        );
        assert_eq!(set, before);
    }
}
