# Plan: #23, post-build CLI check

## Interface

No Rust code. The deliverable is one step of `.github/workflows/smoke-test.yml`, called by `release.yml` on every tag, between the build and the npm publish:

```bash
mkdir sandbox && cd sandbox
git init -q
"$RULELINK" init --id-prefix RULE
"$RULELINK" check        # exit 0 on an empty Source, "no Rules yet"
```

One sentence: the release fails if the built binary cannot set up a clean repository and pass its first `check`.

- **Misuse:** the step ran `init --template greenfield --yes`, options `init` never had. It was hidden behind `FULL_FLOW: "false"`, so it never failed. The flag goes; the step always runs. A future removed option then fails the release instead of being skipped.
- **Ownership:** the workflow only runs commands. What `init` writes and what `check` prints stay tested by the `init` and `check` end-to-end tests (`tests/e2e/tests/init.rs`, `check.rs`); the smoke test checks the exit codes only, so a message change does not break the release.
- `--id-prefix RULE` is the default value, kept so the documented option is exercised on every platform.

## Feedback loop

No unit test can run a GitHub workflow. The step is replayed locally against `target/debug/rulelink` with a throwaway script (same commands, fresh `mktemp -d`):

- before: `init --template greenfield --id-prefix RULE --yes` exits 2 (`unexpected argument '--template'`): red for the right reason.
- after: `init --id-prefix RULE` exits 0, `check` exits 0 with "The rules file has no Rules yet".

On CI, `release.yml` runs only on tags; `dist plan` (in `moon ci`) checks that the workflow is still wired as a host job. `actionlint` is not installed in the repository; the YAML is checked by parsing it.

## Input boundaries

The step takes no user input: the binary path comes from the unpack step (`$RULELINK`, already quoted), the sandbox is a fresh directory. Windows runs it under `bash` (job default), as the other steps.

## Docs

Done in the first commit: crates.io and `cargo install` leave the MVP (repository/01, repository/02, architecture/00, product/02), and the smoke-test paragraph of repository/02 §7 describes this step. ADR-0004 already describes the installer checks and stays.

## Dependent tickets

None open depends on #23. #60 (`doctor`) could add `rulelink doctor` to the same step later; not in this ticket.
