# Plan: `rulelink doctor` (#60)

## Scope
`doctor` diagnoses the setup: `rulelink.toml` is valid, the Source exists, is readable, parses and has a supported `format`. Not covered: integrity (`check`), skills, CI, adapters, Git.

## Design
- `app::doctor::run(root, cancel) -> Result<Diagnosis, Error>`: a thin use case over `Workspace::open` and `read_ruleset`. No rule lives in the CLI.
- Several problems in one run: `rulelink_config::load` already collects every configuration problem into one `Error::Invalid`; `doctor` reuses it rather than a second validator. The Source is read only after the configuration is accepted, as an invalid one may hide which Source is meant.
- Exit codes come from `Error::exit_code`: 2 for configuration, 3 for Source. No new error variant, no new exit code.
- `WrongShape` (valid JSON, not a rule set) is not a setup problem: it is `RL100`, integrity, left to `check`.
- Output: healthy lines on stdout; problems are the error of the command on stderr (as for `init`).
- Reads only: `Workspace::open` and `read_ruleset` write nothing; tested.

## Input boundaries
Takes no argument or option. Inputs: `rulelink.toml` and the Source file.
- Missing / unreadable / invalid TOML / wrong version: config error, exit 2.
- Hostile text (control characters) in file names or values: printed through `Presenter`, which escapes them.
- Source missing, unreadable, not JSON, unsupported format: exit 3.
- Huge or non-UTF-8 file: same reader as `check`; nothing new.

## Seams
e2e per exit code (`tests/e2e/tests/doctor.rs`); no unit test, the use case holds no logic of its own.

## Deferred (designed in docs/architecture/09)
`--format`, skills, CI and adapter checks: later tickets.
