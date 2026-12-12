# Plan 01: Recipes runner, `recipe exec` and `file-import` (#93)

Design: `docs/architecture/11-recipes.md`, ADR-0008. Public pages: `docs/public/cli/recipe-exec.md`, `docs/public/concepts/recipes.md`.

## 1. Interface

```rust
// rulelink-adapter-sdk, module `recipe` (apart from `storage`)
pub struct RecipeContext { project_root, cancel, source: Arc<dyn SourceStorage>, id_prefix: IdPrefix }
#[async_trait] pub trait Recipe: Send + Sync {
    fn create(settings: RawTable, context: &RecipeContext) -> ConfigResult<Self> where Self: Sized;
    fn id(&self) -> &'static str;
    fn description(&self) -> &'static str;
    async fn prepare(&self) -> Result<Preparation, RecipeError>;   // #[non_exhaustive] Ready | NeedsAuthentication(String)
    async fn next(&self, history: &History) -> Result<Next, RecipeError>; // Next { step, memo }
}
pub enum Step { Ask(Question), Warn(String), Reject { question, reason }, Done(Summary) }
pub struct History(Vec<Entry>)   // Entry { event: Asked{question, answer} | Warned | Rejected, memo }

// rulelink-app, module `recipe`
pub async fn exec(project: &Workspace, id: &str, answers: &[String], asker: &mut dyn Asker) -> Result<Summary, Error>;
#[async_trait] pub trait Asker { async fn ask(&mut self, q: &Question) -> Result<Reply, Error>; fn warn(&mut self, message: &str) -> Result<(), Error>; }

// rulelink-import
pub fn read_file(root: &Path, path: &Path) -> Result<Proposals, FileError>   // moved from app::import
```

The context also holds the Identifier prefix: an import Recipe needs it to let Rulelink allocate Identifiers. `11-recipes.md` §4.2 is updated.

## 2. Misuse

- Call order (`create`, `prepare`, `next` loop, unknown-answer warning) is hidden in `exec`: the CLI cannot skip `prepare` or forget the warning.
- `--answer` parsing lives in the core (`PresetAnswers::parse`), the CLI passes the raw strings.
- A preset Answer is consumed once: after a `Reject`, the core never feeds the same refused value again (it stops instead).
- A Recipe looping forever is cut after `MAX_STEPS` with an internal error.

## 3. Ownership

| decision | owner |
| --- | --- |
| Question/Answer/Step types | adapter-sdk `recipe` |
| `--answer` split at first `=`, unknown-id warning, Reject policy | app `recipe` |
| Acceptability of an Answer | the Recipe |
| Proposals file reading and limits | import crate (`read_file`) |
| Terminal prompting, choice-number parsing, Ctrl-C | cli `terminal` |
| Error class | app `error` (`RecipeError` matched variant by variant) |

## 4. One sentence

`exec` runs the Recipe named `id` against the project until it is done, answering its Questions from `answers` first, then from `asker`.

## Smells checked

- Temporal coupling: avoided by `exec`.
- Primitive obsession: `QuestionId`, `Answer`, `RecipeContext.id_prefix: IdPrefix`.
- Domain logic in app/cli: file reading moves from app to the import crate; the Recipe crate holds the import Step.
- Wrong error class: `RecipeError::{Input, Storage, IdentifiersExhausted, Service, Internal}` → 2, Source mapping, 3, 4, 10. Interruption → 130 (00 §9.2).
- Catch-all: `RecipeError::Input` boxes the typed cause (`FileError`) instead of a `String`.

## DRY

Looked for: proposals reading (`app::import::read_bounded`) → moved to `rulelink_import::read_file`, used by `import file` and `file-import`. Outcome lines (`import_file::line`) → moved to the Recipe; `import file` keeps its dry-run variant until #95 removes it. Control-character escaping → reuse `presenter::escaped`.

## Dependent tickets

| ticket | reuses | missing here |
| --- | --- | --- |
| #95 remove `import file` | `file-import`, `read_file`, e2e port | removal, docs, Skill |
| #97 `jira-import` | contract, runner, registry, `RecipeError::Service`, exit 4, `Preparation` | `[recipe.<id>]` settings (empty table passed today), regex extraction |
| #98 `jira-ticket-import` | Choice questions, Reject policy, memos, terminal choice parsing | — |

## input-boundaries

- `<id>`: looked up in the registry; unknown → input error naming it and the known ids. Test: e2e.
- `--answer`: split at first `=`; no `=` or empty id → input error quoting the value. Repeated id → several values. Test: e2e.
- `path` Answer: relative to project root; same checks as `import file` (not found vs unreadable, directory, 2 MiB bound while reading, UTF-8). Paths with `..` are allowed as for `import file` (a file the user names, not configuration). Test: ported e2e.
- Terminal input: line read with a bound (64 KiB) so a huge paste cannot exhaust memory; EOF → cancelled.
- Failure: nothing written before the reconciliation succeeds; JSON adapter writes atomically.
- Text shown in the terminal (Question text, labels, reasons, summary) is escaped for control characters.
