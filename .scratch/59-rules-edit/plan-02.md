# Plan 02: Rule lifecycle as a transition table, without the `retired` list (#80)

Done in PR #79, on top of `rules edit`, as the user asked.

## Deliverables (strategic-programming)

- **Deep operation.** `RuleSet::{approve, reject, obsolete, edit}` keep their signatures. Behind them, one transition table and one lookup replace `position(id, &str, RuleStatus)` and `retire`.
- **The table.** `RuleStatus::after(self, Action) -> Option<RuleStatus>` is the only place that lists the allowed moves:
  `Proposed+Approve→Validated`, `Proposed+Reject→Rejected`, `Proposed+Edit→Proposed`, `Validated+Obsolete→Obsolete`.
  `Action::required(self) -> RuleStatus` is derived from the table (the single status from which it is allowed), so the refusal message keeps "a proposed Rule is required".
- **Typed action.** `pub enum Action { Approve, Reject, Obsolete, Edit }` with `Display` (`approve`, …). It replaces `&'static str` in `LifecycleError::{TransitionRefused, SharedIdentifier}`. The messages stay byte for byte.
- **Lookup.** `RuleSet::find(&id) -> Result<Option<&Rule>, SharedIdentifier>` and `find_mut`. The old `find` (first match) and `standing`/`only` merge into these. `Standing` goes, because `RetiredWithoutRule` was its only reason to exist. `app::Located` holds `rule: Rule`.
- **Order of checks.** Set-level checks first (replacement exists and is not self, related exist and are not self), then `find_mut`, then the table, then the change. A refusal still changes nothing. Change: for an unknown Rule *and* an unknown replacement, the replacement error now comes first. This is accepted as an edge case and covered by no test today.
- **`retired` removed.** Gone from `RuleSet`, `add` (the numbering takes the max of the sequence and the Rules present), `put` (it refuses only to put a stored rejected/obsolete Rule back as proposed/validated), `check` (RL102, `Problem::Retired`, `IdentifierAt::Retired`), `link::context` test, the JSON adapter tests and the schema (`cargo xtask schemas`).
- **Old files.** `deny_unknown_fields` already refuses the key. `shape::refuse_positional` adds a dedicated WrongShape: "`retired` is no longer part of the rules file: delete it; a rejected or obsolete Rule keeps its Identifier retired". `check` shows it as RL100, and other commands exit with 3.

## input-boundaries

- Rules file (JSON): the new `retired` refusal runs before serde and has no line. It is tested in `check_source.rs`. Everything else is unchanged.
- `rulelink.toml` `[check.levels]`: `reused-retired-id` is now an unknown name, so it is a configuration error (exit 2). There has been no release, so nobody relies on it.
- CLI arguments: unchanged.

## Seams

- Unit tests: the table in `rule.rs`, the transitions in `lifecycle/*` (the shared fixtures stay), `put.rs`, `check` source/links.
- e2e: `check_source`, `rules_lifecycle`, `explain`, canonical outputs.
