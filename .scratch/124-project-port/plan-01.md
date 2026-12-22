# Plan 01: one port for local and Remote projects (#124)

A refactor: no command, message, exit code or file changes. The unit and e2e tests that exist are the feedback loop, and stay unchanged.

## Interface

`pub(crate) trait Project` in `crates/app/src/project/`, with `LocalProject` and `RemoteProject`. `Workspace::port()` gives it to the use cases.

| method         | local                                | Remote                                   |
| -------------- | ------------------------------------ | ---------------------------------------- |
| `read`         | reads the Source                     | the state read when opening, canonical   |
| `save`         | writes the whole Source once         | one `PUT` per Rule changed since `read`  |
| `add`          | numbers with `rules.prefix`, saves   | checks relations, then `POST`            |
| `levels`       | `[check.levels]`                     | from the state                           |
| `destination`  | `Destination::Source`                | `Destination::Receiver`                  |
| `label`        | `source.path` as written             | URL, Tenant and project                  |
| `report`       | default: nothing, `false`            | sends the report and the Git state       |
| `local_source` | the Source                           | default: `ConfigError::NoRulesFile`      |
| `is_remote`    | default: `false`                     | `true`; wording only                     |

Differences from the sketch in the issue:

- `read` gives a `StoredRuleSet` and a `StorageError`, not a `RuleSet` and an `Error`: `check` needs `canonical` and the line of a wrong shape, and `doctor` accepts that shape. One method then serves every use case.
- `save` takes no `before`: `RemoteProject` holds the state it compares with, so a caller cannot pass the wrong one.
- `levels` and `destination` return a `Result`: a setting read but never parsed is an internal error today, and stays one.

## Misuse

- Saving a Rule set that did not come from `read`: documented on `save`; only `rules.rs` calls it.
- Writing twice through one open project: a Remote's `read` keeps giving the state read when opening, as before this change. Documented on `read`; no use case does it.
- A new method with a wrong default: the trait doc says when a default is allowed. Without one, the compiler asks both sides.

## Ownership

`Workspace::open` picks the side. `rules.rs` keeps the transitions; the adapters keep the storage; the CLI keeps the wording.

One sentence: `Project` is where the Rules and levels of an open project are read and written.

## Smells

Fixed: a layer that knows which storage it talks to (the reason for the ticket). No new input, so `input-boundaries` does not apply.

## DRY

Looked for an existing port to reuse: `SourceStorage` has no levels, no numbering and writes whole, so a Remote cannot implement it (ADR-0009). `Destination` is reused as is.

## Dependent tickets

No ticket is blocked by #124. In the Rust crates, #125 and #126 are expected to change only `adapters/remote`, behind `RemoteProject`. #110 (API Source) is a `SourceStorage`, so it would go under `LocalProject`, with two gaps it inherits: `add` always numbers with `rules.prefix`, while #110 leaves open who allocates Identifiers, and `label` is an internal error for a Source without `source.path`.
