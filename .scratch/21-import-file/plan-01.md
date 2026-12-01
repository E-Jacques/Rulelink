# Plan 01: `rulelink import file <path>` (#21)

Decisions taken with the maintainer (2026-12-01):

1. A proposal without `origin` gets `{"kind": "import"}`: a Rule's origin is always filled in when it is imported.
2. A top-level `$schema` is accepted and ignored; a JSON annotation never blocks an operation. The rules file still refuses it: #74.
3. Every invalid proposal is reported (its first problem each), not only the first one. Malformed JSON stops at the parse error, with line and column.
4. `\r\n` is stored as `\n`, in import and in `rules add`; a lone `\r` is a refused control character.
5. One output line per proposal, in file order, then `N created, M skipped`. Dry run: `Would create` / `Would skip`, `N to create, M to skip`, then `Nothing was changed (dry run).`

From the ticket, not re-asked: only `--dry-run`; no merge or update mode, no fuzzy match, no prompt; duplicates by statement against every Rule (rejected included) and earlier proposals; 2 MiB cap; `id`/`status` accepted with any value and ignored; any other key refused, `evidence` and `confidence` included.

The public contract is `docs/public/cli/import-file.md` and `docs/public/concepts/proposals-file.md`. `docs/architecture/05-import.md` (interactive confirmation, title similarity, `--merge`, `--origin`, `evidence`/`confidence`, `extensions.x-retrodoc`) is updated in step 8 to this MVP.

## 1. Plan

**Interface.**

```rust
// rulelink-model: what every Rule value goes through, and the statement comparison
pub enum DraftError { …, ControlCharacter { field: &'static str, found: char } }
impl Origin { pub fn new(kind: &str, reference: Option<&str>, url: Option<&str>) -> Result<Self, DraftError> }
impl RuleDraft {
    pub fn with_origin(self, origin: Origin) -> Self;
    pub fn title(&self) -> &str;
    pub fn statement(&self) -> &str;
}
pub struct StatementKey(String);                // case, accents and whitespace runs folded
impl StatementKey { pub fn of(statement: &str) -> Self }

// rulelink-import: the proposals format and the reconciliation
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
pub struct Proposals(Vec<RuleDraft>);           // every draft valid, origin filled
impl Proposals { pub fn parse(text: &str) -> Result<Self, ProposalsError> }
pub enum ProposalsError { ByteOrderMark, Malformed(serde_json::Error), WrongShape(String), Invalid(Vec<InvalidProposal>) }
pub struct InvalidProposal { pub number: usize, pub problem: String }
pub fn import(set: &mut RuleSet, prefix: &IdPrefix, proposals: Proposals) -> Result<Vec<Outcome>, AddError>;
pub struct Outcome { pub number: usize, pub title: String, pub result: Imported }
pub enum Imported { Created(RuleId), Skipped(SameStatement) }
pub enum SameStatement { Rule(RuleId), Proposal(usize) }

// rulelink-app
pub async fn import::file(project: &Workspace, path: &Path, dry_run: bool) -> Result<Vec<Outcome>, Error>;
```

**Misuse.**

- A caller cannot import an unchecked proposal: `Proposals` is only built by `parse`, which validates every item through `RuleDraft::new` and `Origin::new`.
- A caller cannot get a half-imported Rule set: `import` works on a copy and replaces `set` only when every proposal went through; on `AddError` the set is unchanged.
- A caller cannot forget the duplicate check or the `proposed` status: `import` is the one operation; it allocates through `RuleSet::add`, which only makes `proposed` Rules.
- `dry_run` is a parameter of the one app call, so a preview and an import cannot diverge: the same code computes both and only the write is skipped.

**Ownership.**

| Decision                                                   | Layer                                     |
| ---------------------------------------------------------- | ----------------------------------------- |
| Control characters, `\r\n`, trim, empty, duplicates, title length | model (`RuleDraft::new`, `Origin::new`)  |
| When two statements are the same                           | model (`StatementKey`)                    |
| Format of the proposals file, `$schema`, ignored `id`/`status`, default origin | import (`Proposals::parse`) |
| Skip against the Source and earlier proposals, allocation  | import (`import`)                         |
| File size cap value                                        | import (`MAX_FILE_BYTES`)                 |
| Reading the file, its errors naming the path, write or not | app (`import::file`), `Error::Input`      |
| Lines, wording, totals, dry-run sentence                   | CLI (`import_file.rs`)                    |

**One sentence.** `import::file` imports the proposals of a file into the Source as `proposed` Rules.

**Smells.**

- Temporal coupling: none. `parse` then `import` is enforced by the type (`Proposals`).
- State mutated before validation: `import` works on a clone; app writes only after `import` succeeds, and only when a Rule was created.
- Primitive obsession: proposals become `RuleDraft` at the parse; statements compare as `StatementKey`.
- Domain logic in app/cli: none; the cap, format and duplicate rule live in `import`/`model`.
- Wrong error class: everything about the proposals file is Input (2), including unreadable; the Source stays Source (3); identifier exhaustion stays Source (3).
- Catch-all error: `ProposalsError` holds only the causes of one file failing to be proposals; app matches every variant. `DraftError` gains one variant, mapped by the existing blanket `From` (every variant is a refused value, still true).
- Policy on a data type: the default origin is import policy, so it lives in `parse`, not in `RuleDraft`.
- Display text in the core: the item problem is the model/serde message (shared with `rules add`); the line wording stays in the CLI.

## 2. DRY

Looked for: text folding (`search::fold`: reused by `StatementKey`), field validation (`RuleDraft::new`'s `non_empty`/`unique_items`: extended once, reused by import and `rules add`), "refuse arrays where objects belong" in `adapters/json/src/shape.rs` (same problem; solved here by parsing each object from its raw text after checking it starts with `{`, because a `serde_json::Value` drops duplicate keys), `update_source` in `app/rules.rs` (not reused: import must not write when nothing is created or in dry run; reuses `read_source`), Source-path error naming (`in_rules_file`, unchanged).

## 3. Roadmap

| Dependent ticket          | Reuses                                                            | Missing                                                                                    |
| ------------------------- | ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| #22 skills (`retrodoc`)   | `import file --dry-run`, `import file`, the proposals file page   | The skill's reference file on the format: written by #22 from the concept page. No JSON output: #22 says `--format json` exists only on `check` and `context`. |
| #59 `rules edit` (related) | `DraftError::ControlCharacter` and the `\r\n` rule, via the model | Nothing: editing a field must go through the same model checks.                            |

## 4. Input boundaries

Inputs: `<path>`, `--dry-run`, `rulelink.toml` (unchanged `Workspace::open`), the proposals file, the rules file, and `rules add` text options.

| Check                         | Status                                                                                                                       |
| ----------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Parse at the edge             | The file becomes `Proposals` (all `RuleDraft`) in one call; origin becomes `Origin` via `Origin::new`. Tested.               |
| Normalise and bound           | Trim, `\r\n` → `\n`, control characters refused, empty values and duplicates refused, title ≤ 120, file ≤ 2 MiB (metadata and a bounded read). Tested. |
| Strict configuration          | Unknown keys at every level refused except top-level `$schema`; `proposals` required; arrays where objects belong refused; duplicate keys refused. Tested. |
| Paths                         | `<path>` is the user's own file, relative to the current directory, may be outside the project (it is read, never written). Not found, directory and unreadable are told apart. |
| Failure: files untouched      | Nothing written on any error, in dry run, or when nothing is created. Tested.                                               |
| Atomic write                  | Through `write_ruleset` (unchanged).                                                                                         |
| Corrupted Source              | Reported with exit 3, never overwritten. Tested.                                                                             |
| Errors                        | Every message names the file; item errors name the proposal number; malformed JSON gives line and column. Tested per class. |

## 5. Slices

1. Model: control characters and `\r\n` in `RuleDraft::new` (`rules add` e2e goes green).
2. Model: `Origin::new`, `with_origin`, `StatementKey`.
3. Import: `Proposals::parse` with unit tests on every shape.
4. Import: `import` reconciliation with unit tests.
5. App + CLI: `import::file` and `import file` (page e2e goes green).
