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
| Rule given to `write_rule` | a retired Identifier with no Rule left is `Refused` |

## Slices and seams

1. `RuleSet::put`: unit tests in the model.
2. SDK contract: compiled through its doc example.
3. `JsonAdapter`: unit tests through the traits.
4. Config, app, CLI: existing unit and end-to-end tests, plus three new end-to-end tests.

## Known limits

- The JSON adapter's `async` methods do blocking file access: the CLI has nothing else to run meanwhile.
- It does not check the cancellation signal: no signal handler sets it yet, and `StorageError` has no category for it.
- Simultaneous writes are not detected (postponed).
