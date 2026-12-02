# Plan 01: `rulelink rules edit <ID>` (#59)

The public contract is `docs/public/cli/rules-edit.md`. Decisions the ticket left open, taken here and written on the page:

1. At least one option is required. Enforced by a clap argument group: a usage error, exit code `2`, with clap's list of the options.
2. `--related` naming the edited Rule itself is refused (`input-boundaries`: self-references).
3. A Rule whose Identifier is listed as retired but still `proposed` can be edited: editing does not put the Identifier back into use (approve still refuses it).
4. A shared Identifier is a Source error (exit `3`), as for the lifecycle commands.

## 1. Plan

**Interface.**

```rust
// rulelink-model
pub struct RuleEdit { /* each field Option<…>, validated like RuleDraft */ }
impl RuleEdit {
    pub fn new(
        title: Option<&str>, statement: Option<&str>, applications: Option<&[String]>,
        module: Option<&str>, covered: Option<&[String]>, excluded: Option<&[String]>,
        related: Option<&[RuleId]>,
    ) -> Result<Self, DraftError>;
}
pub enum EditError { Refused(LifecycleError), UnknownRelated(RuleId), SelfRelated(RuleId) }
impl RuleSet { pub fn edit(&mut self, id: &RuleId, edit: RuleEdit) -> Result<(), EditError> }

// rulelink-app
pub async fn rules::edit(project: &Workspace, id: &RuleId, edit: RuleEdit) -> Result<(), Error>;
```

**Misuse.**

- An unchecked value cannot reach the Source: `RuleEdit` is only built by `new`, which runs every value through the same `stored_text` / `unique_items` / `unique_ids` as `RuleDraft::new`.
- No half-applied edit: `RuleSet::edit` checks the Rule (exists, one only, `proposed`) and the related Rules first, then mutates. `update_source` writes only when `edit` succeeded.
- `None` means "keep"; there is no way to express "clear", so a caller cannot clear a field by mistake.

**Ownership.**

| Decision                                                            | Layer                                                 |
| ------------------------------------------------------------------- | ----------------------------------------------------- |
| Trim, control characters, empty, duplicates, title length           | model (`RuleEdit::new`, shared helpers of `draft.rs`) |
| Only `proposed`, unknown/shared Identifier, related exist, not self | model (`RuleSet::edit`)                               |
| A list option replaces the list; scope rebuilt from both lists      | model (`RuleSet::edit`)                               |
| Read, edit, write once                                              | app (`rules::edit`)                                   |
| Error class (Input / Source), naming the rules file                 | app (`From<EditError>`, `refused`)                    |
| At least one option, empty repeated option means "not given"        | cli (clap group, `Vec` → `Option`)                    |

**One sentence.** `rules::edit` replaces the given fields of one `proposed` Rule in the Source.

**Smells checked.**

- Temporal coupling: none; one call.
- State mutated before validation: `RuleSet::edit` validates first (as the lifecycle transitions do).
- Primitive obsession: the Identifier is a `RuleId`, values a validated `RuleEdit`.
- Domain logic in cli: only "at least one option" lives in cli. An empty `RuleEdit` is a valid no-op in the model, so no rule is lost if another surface skips the check.
- Catch-all error: `EditError` has one variant per cause; app matches every variant by name.
- Display text in the core: messages follow the existing `AddError` / `LifecycleError` style (they name the option), no new style.

## 2. DRY

- Looked for: value validation (`stored_text`, `unique_items`, `unique_ids` in `draft.rs`), status check (`RuleSet::position` in `lifecycle/mod.rs`), related-exists check (`RuleSet::add`), read-change-write (`app::rules::update_source`), refusal classification (`app::rules::refused`), Identifier parsing (`RuleId::parse`).
- Reused all of them. `RuleEdit` lives in `draft.rs` next to `RuleDraft` to reach the private helpers. `RuleSet::edit` lives in `lifecycle/edit.rs` to use `position` (it is not a transition, but it is a change gated on the status, the same check).

## 3. Roadmap

`gh api …/issues/59/dependencies/blocking` lists nothing.

| Ticket                                               | Reuses                               | Missing                                                                            |
| ---------------------------------------------------- | ------------------------------------ | ---------------------------------------------------------------------------------- |
| #76 typed causes in `app::Error`                     | `EditError` stays typed in the model | `app::Error` still flattens it to a string, as every other use case; #76 owns that |
| Architecture 01 `--keep-validated`, `--dry-run` (V1) | `RuleEdit`, `RuleSet::edit`          | not in this ticket; architecture 01 is updated to the MVP                          |

## Input boundaries

| Input                              | Check                                                                                                                           |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| `<id>`                             | `RuleId::parse`: trimmed, blank refused (exit 2). Unknown → `RuleNotFound`, exit 2.                                             |
| `--title`                          | trimmed, not empty, ≤ 120 characters after trimming, no control character but `\n` `\t`, `\r\n` → `\n`                          |
| `--statement`, `--module`          | same, without the length bound                                                                                                  |
| `--app`, `--covered`, `--excluded` | each item as above; duplicates after trimming refused                                                                           |
| `--related`                        | each parsed by `RuleId::parse`; duplicates refused; must exist; must not be the edited Rule                                     |
| Source                             | read and written by the Storage adapter as for `add`: missing/corrupt → exit 3, never overwritten; atomic write; Canonical form |
| Failure                            | every refusal before mutation; e2e asserts the file is byte-identical                                                           |
| Arithmetic                         | none                                                                                                                            |
| Paths / configuration              | unchanged; `open` as the other commands                                                                                         |

## Tests

- e2e `tests/e2e/tests/rules_edit.rs`: documented example, each option, canonical form, every refusal leaves the Source untouched, shared Identifier → 3.
- model unit tests in `lifecycle/edit.rs`: each field kept/replaced, scope rebuilt, refused unless `proposed`, unknown, shared, unknown related, self related, nothing changes on error.
- model unit tests in `draft.rs`: `RuleEdit::new` validates like `RuleDraft::new`.
- cli parse test: no option is a usage error.
