# Plan: storage adapter traits

Design: `docs/architecture/02-sources-of-truth.md` section 5 and ADR 0007. Stacked on #68.

## Decided at implementation time

- #68 needs the canonical and wrong-shape facts: `read_ruleset` returns `StoredRuleSet`, and a wrong shape is `StorageErrorKind::WrongShape`. No inspection method or new trait.
- Command output keeps naming the path of the configuration. `rulelink-config` reads it in one place, `Loaded::source_path`.

## Interface

| Where | What |
| --- | --- |
| `adapter-sdk` | `StorageAdapter`, `RuleReader`, `RuleWriter`, `SourceStorage`, `StorageError`, `WriteOutcome`, `StoredRuleSet`, `AdapterContext`, `CancellationToken` |
| `model` | `RuleSet::put`: the checks of `write_rule`, shared by every adapter |
| `adapter-json` | `JsonAdapter` is the whole public surface |
| `config` | the catalog maps a kind to a `create`; `load` also returns the Source adapter |
| `check` | `Source::Rules` takes `canonical` in place of the file text |
| `adapter-scan-fs` | `scan` no longer takes the rules file |
| `app` | use cases that touch the storage are `async`; one conversion from `StorageError` |

Not exported yet, for lack of a caller: importer and publisher traits.

## Input boundaries

| Input | Handling |
| --- | --- |
| `[source]` | checked only by `create`: unknown keys, `path` inside the project |
| Rules file | missing, unreadable, not UTF-8, not JSON, wrong shape, other format: one `StorageError` category each |
| Existing file on `init` | `AlreadyExists`, left as it was; `rulelink.toml` just written is removed |
| Write failure | `WriteFailed`, exit 3; temporary file removed, previous file intact |
| Rule given to `write_rule` | a retired Identifier (listed in `retired`, or held by an `obsolete` or `rejected` Rule) is `Refused` if no Rule holds it or the Rule would come back into use. An Identifier that several stored Rules have means the stored content is `Invalid`. Its fields are not checked: the caller must give a valid Rule |
| Stored content on `write_ruleset` | what cannot be read as a Rule set is never replaced |
| Rules file seen by the scan | scanned like any file (user's decision); Rule text can cite. `.rulelinkignore` prevents it |

## Planning answers

- **Interface:** the traits of 02 section 5.1. The caller sees `create`, then reads and writes.
- **Misuse:** writing without reading first (the write checks the stored content itself); saving a retired Identifier (`put` refuses it); adding a Rule under an Identifier in use (not detected: allocate first); two writers at once (not detected, postponed); calling `init` before `rulelink.toml` exists (the adapter needs its settings).
- **Ownership:** settings are checked by the adapter, the checks on saving a Rule by the model, exit codes by `app`, printing by the CLI.
- **One sentence:** each use case reads the Rule set and applies one change or report to it. `init` is the exception: it writes the configuration, then creates the Source.
- **Smells:** temporal coupling in `write_ruleset`, fixed. Left: `config` reads the adapter's `path` for output (user's decision); unreachable internal states reported as configuration errors; `put` takes an unchecked `Rule`.
- **DRY:** reused `TableParser`, `ProjectPath`, `RuleSet::retire` and the temporary-file write; the checks of `write_rule` are extracted into `RuleSet::put`.

## Dependent tickets

| Ticket | Reuses | Still missing |
| --- | --- | --- |
| #60 `doctor` | `create`, `read_ruleset`, `StorageError` | a failed load drops the created adapter, so a mistake in another section hides Source problems (decided for now: D6 of the configuration design); unreachable internal states exit 2 |
| #21 JSON file Import | `RuleSet::add` with `RuleDraft`, then `write_ruleset`: every imported item is a new Rule, which `put` does not allocate | `RuleDraft` cannot carry `origin`, which an imported item may have; skipping and reporting duplicate statements; refusing control characters, in `rules add` too. Also, imported Rule text is scanned: it can cite a Rule or add an RL001. The ticket must handle this, or users ignore the rules file. `init` writes no ignore entry, and existing projects have none |
| #59 `rules edit` | `write_ruleset` or `write_rule` | validation of an edited Rule shared with `add`: `put` does not check fields |

## Slices and seams

1. `RuleSet::put`: unit tests in the model.
2. SDK contract: compiled through its doc example.
3. `JsonAdapter`: unit tests through the traits.
4. Config, app, CLI: existing unit and end-to-end tests, plus three new end-to-end tests.

## Known limits

- The JSON adapter's `async` methods do blocking file access: the CLI has nothing else to run meanwhile.
- It does not check the cancellation signal: no signal handler sets it yet, and `StorageError` has no category for it.
- Simultaneous writes are not detected (postponed).
