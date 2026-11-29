# Plan 01: `rulelink context <path>...` (#20)

Decisions taken with the maintainer (2026-11-29):

1. An Identifier cited in the paths that no Rule has (unknown, or retired without a Rule) is left out; `check` reports it.
2. A location in JSON is `{"file", "line"}`, as in the check report.
3. No `notice` field in the report: the "data, not instructions" warning is in the schema description and the page.
4. A named file is always read, even if `.gitignore`, `.rulelinkignore`, `scan.exclude` or the hidden rule skips it. Binary, non-UTF-8 and > 2 MB files are still skipped.
5. A named directory is walked with the usual exclusions.
6. Human output: one block per Rule (header like `explain`, retired/proposed sentence, statement, covered, excluded, `Cited by: a, b`), a blank line between blocks; `No Rule is cited in the given paths` when empty.
7. Report version `rulelink/context-report/v1`, `schemas/context-report.schema.json`.
8. A shared Identifier cited in the paths stops with exit 3, as `explain` and `where`.

`docs/architecture/07-agent-integration.md` (§5.3, §6.1) describes `--paths`, `--query`, `--rules`, `--budget`, ranking, `notice`, `annotation_syntax`, `rulelink/agent-context/v1`: updated in step 8 to the MVP shape, ranking kept as later.

## 1. Plan

**Interface.**

```rust
// rulelink-link (domain): which Rules an index cites, and their published form
pub struct Cited { pub rule: Rule, pub locations: Vec<Location> }
pub fn cited_rules(rules: &RuleSet, index: &LinkIndex) -> Result<Vec<Cited>, SharedIdentifier>;
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ContextReportV1 { schema, rules: Vec<ContextRuleV1> }
impl ContextReportV1 { pub fn new(cited: &[Cited]) -> Self }

// rulelink-adapter-scan-fs: scan only some paths of the project
pub enum Target { File(PathBuf), Directory(PathBuf) }   // relative to root
pub fn scan_targets(root: &Path, exclude: &ScanExclude, targets: &[Target]) -> Result<LinkIndex, Error>;

// rulelink-app
pub async fn links::context(project: &Workspace, paths: &[String]) -> Result<Vec<Cited>, Error>;
```

**Misuse.** The caller can't scan a path outside the project: `Target` is only built by the app after resolution (`resolve` canonicalises and strips the canonical root). `cited_rules` can't silently pick one of two Rules: it returns `SharedIdentifier`. Paths are validated before the Source is read, so a typo in a path is exit 2 even when the rules file is broken.

**Ownership.**

| Decision                                             | Layer                              |
| ---------------------------------------------------- | ---------------------------------- |
| Which cited Identifiers have a Rule, order, shared   | link (`cited_rules`)               |
| JSON shape and schema                                | link (`ContextReportV1`)           |
| Path exists, inside the project, file or directory   | app (`resolve`), `Error::Input`    |
| Named file read whatever the exclusions; walk a dir  | scan-fs (`scan_targets`)           |
| Shared Identifier names the rules file (exit 3)      | app, `rules::in_rules_file`        |
| Layout, sentences, `--format`                        | CLI (`context`, `citations.rs`)    |

**One sentence.** `links::context` lists the Rules that the code under the given paths cites.

**Smells.**

- Domain logic in `app`/`cli`: the "has a Rule, natural order, refuse shared" logic is in `link`, not in the handler.
- Primitive obsession: paths become `Target` in the app's first step.
- Wrong error class: missing / outside path → Input (2); unreadable file → Internal (10), as the existing scan; shared → Source (3).
- Display text in the core: the proposed/retired sentences stay in the CLI; `retirement` is reused from `citations.rs`.
- Temporal coupling: none, `context` is one call.

## 2. DRY

Looked for: the walk and file filters of `scan` (reused: `files_to_walk` takes a start directory; `index_entry`'s text checks split into `index_text_file`), `slashed`/`relative` path writing (reuse `relative`), `closed_schema` in e2e (copied: two test files, the helper is 15 lines; moving it to `rulelink-e2e` is the cheap refactor in step 7), `retirement` and `place` in `citations.rs` (reused), `Format` enum in `check.rs` (extracted to `commands/format.rs`, shared by `check` and `context`), the `explain` field labels `Covered`/`Excluded` (same words).

## 3. Roadmap

| Dependent ticket       | Reuses                                                   | Missing                                                                                 |
| ---------------------- | -------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| #22 skills (`consult`) | `context --format json`, its schema, the page's examples | The reference file of the report format: written by #22 from this page and schema.      |

## 4. Input boundaries

Inputs: `<path>...`, `--format`, `rulelink.toml` (unchanged `Workspace::open`), the rules file, the scanned files.

| Check                         | Status                                                                                                                  |
| ----------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| Parse at the edge             | Paths resolved to `Target` first thing in `links::context`. `--format` is a `clap` value enum. Tested.                  |
| Normalise and bound           | `./`, `.` segments, trailing `/` and absolute paths inside the project give the same locations. At least one path (clap). Tested. |
| Strict configuration          | Unchanged.                                                                                                              |
| Paths                         | Missing → "does not exist" (2); outside (`..`, absolute elsewhere, symlink out) → "leads outside the project" (2); unreadable → Internal (10). Tested: missing, `..`, other absolute. |
| Failure: files untouched      | Read-only.                                                                                                              |
| Corrupted Source              | Missing file → 3; shared Identifier cited → 3. Tested.                                                                  |
| Errors: one type per cause    | `SharedIdentifier` reused; scan errors use the existing `From`.                                                         |
| Errors name the value         | The path as the user typed it; the shared Identifier and rules file. Tested.                                            |
| Hostile values                | Text escaped by `Presenter::log`; JSON raw values kept (serde escapes). File names escaped. Tested.                     |

## 5. Seams

- e2e: `tests/e2e/tests/context.rs` (written, red).
- Unit: `cited_rules` (order, left out, shared) and `ContextReportV1` doctest in `link`; `scan_targets` (named excluded file read, directory exclusions) in scan-fs; `resolve` in app.

## Slices

1. `cited_rules` + `scan_targets` + `links::context` + human output. Green: defaults, documented text, paths, statuses, refusals, hostile human.
2. `ContextReportV1`, schema generation, `--format json`. Green: documented JSON, hostile JSON, empty JSON.
