# Plan 01: `rulelink explain <ID>` (#18)

Decisions taken with the maintainer (2026-11-29):

1. Refactor: the Identifier lookup returns the Rule itself, so `where` and `explain` share one use case (`links::locate`).
2. Two Rules sharing the Identifier: refused with exit 3, for `explain` and `where` alike.
3. Layout: one labelled line per stored field; a field the Rule does not store is left out.
4. Line breaks and other control characters in a value are escaped (the Presenter's rule since #71).

The ticket decides `explain` takes an Identifier, not a path; `docs/architecture/03-code-linking.md` and `docs/product/01-product-overview.md` still describe `explain <PATH>` and are updated in step 8.

## 1. Plan

**Interface.**

```rust
// rulelink-model
pub enum Standing { Stored(Box<Rule>), RetiredWithoutRule } // was Stored(RuleStatus), Copy; boxed for clippy's large_enum_variant
impl Standing { pub fn is_retired(&self) -> bool }
pub struct SharedIdentifier(pub RuleId);                    // replaces pub(crate) SeveralRules
impl RuleSet {
    pub fn standing(&self, id: &RuleId) -> Result<Option<Standing>, SharedIdentifier>;
}

// rulelink-app (unchanged signature, new content)
pub struct Located { pub standing: Standing, pub locations: Vec<Location> }
pub async fn locate(project: &Workspace, id: &RuleId) -> Result<Located, Error>;
```

`Standing::Stored` owns a clone of the Rule rather than borrowing it, so the app keeps one type instead of mirroring `Standing` with an owned copy (the chart shown to the maintainer had both; this is the same public shape with one type fewer).

**Misuse.** Before, `standing` silently let the first of several Rules answer; a caller could show the wrong Rule. Now the duplicate is an error the caller must handle. The retired test lives on `Standing`, so no caller re-derives it from a status.

**Ownership.**

| Decision                                        | Layer                                   |
| ----------------------------------------------- | --------------------------------------- |
| Parse the Identifier (trim, blank refused)      | model (`RuleId::parse`), called by CLI  |
| Known / retired / shared Identifier             | model (`RuleSet::standing`)             |
| What counts as retired                          | model (`Standing::is_retired`)          |
| Error class of a shared Identifier (Source, 3)  | app, naming the rules file              |
| Scan only once the Identifier is known          | app (`locate`)                          |
| Layout, labels, "not cited" text                | CLI (`explain`, `where`)                |

**One sentence.** `locate` finds how the Source holds an Identifier and the code that cites it.

**Smells.**

- Domain logic in `cli`: `where` decided retirement with `status.retires_identifier()`. Fixed by `Standing::is_retired`.
- Policy on a data type: `standing` chose "first Rule answers" without knowing the caller showed it. Fixed: it refuses.
- Wrong error class: none; shared Identifier is Source (3), like the lifecycle commands.
- Display text in the core: the labels stay in the CLI. The retired sentence is shared by `where` and `explain`, both CLI: one helper module, `commands/citations.rs`, which `context` (#20) can reuse.
- Primitive obsession: none; the argument becomes `RuleId` in the handler's first line.

## 2. DRY

Looked for: the "(rules file: …)" suffix of `rules::refused`, the `file:line` formatting of `where`, the retired sentence of `where`, `SeveralRules`/`only`. Reuse: extract `rules::in_rules_file` from `refused` for `locate`; share `retirement`, `uncited` and the `file:line` line between `where` and `explain` in `commands/citations.rs`; `SharedIdentifier` replaces `SeveralRules` so `only` and `standing` share it.

## 3. Roadmap

| Dependent ticket          | Reuses                                                     | Missing                                                                                      |
| ------------------------- | ---------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| #22 skills (`consult`)    | `explain <ID>` human output, its messages and exit codes   | Nothing: no JSON for `explain` in the MVP (spec). The reference files quote this page.       |
| #20 `context` (not a dependent, same area) | `Standing::is_retired`, the scan              | Several Identifiers at once from paths; it will need its own use case over the scan index.   |

## 4. Input boundaries

Inputs: the `<id>` argument, `rulelink.toml` (via `Workspace::open`, unchanged), the rules file, scanned files.

| Check                                     | Status                                                                                                    |
| ----------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| Parse at the edge                         | `RuleId::parse` first thing in the handler. Tested: blank → 2.                                            |
| Normalise and bound                       | Trim done by `RuleId::parse`. Nothing stored: read-only command.                                          |
| Strict configuration                      | Unchanged `Workspace::open`. Covered by existing tests.                                                   |
| Paths                                     | No path argument. Scan exclusions unchanged (tested in `where_cmd.rs`).                                   |
| Failure: files untouched                  | Read-only; never writes the Source.                                                                       |
| Corrupted Source                          | Reported as exit 3, never written. Tested: missing file, shared Identifier.                               |
| Errors: one type per cause                | `SharedIdentifier` holds one cause. Explicit conversion in `locate`, which adds the rules file path.      |
| Errors name the value                     | Unknown → names the Identifier (2); shared → Identifier and rules file (3). Tested.                       |
| Hostile values                            | Title, statement, module and file names escaped by `Presenter::log`. Tested with ESC, `\n`, `\r\n`.       |

## 5. Seams

- e2e: `tests/e2e/tests/explain.rs` (documented example, defaults, retired, unknown, shared, missing file, hostile) and one test in `where_cmd.rs` (shared).
- Unit: `RuleSet::standing` (unknown, stored, retired without Rule, shared) and `Standing::is_retired` doctest in the model.

## Slices

1. Refactor (no behaviour change except duplicates): `Standing` owns the Rule, `is_retired`, `SharedIdentifier`; `where` uses it. Green: `where_cmd.rs` including the shared test.
2. `explain` command printing header + statement + citations. Green: defaults, retired, unknown, shared.
3. Every optional field. Green: documented example, hostile.
