---
name: verify
description: Run the rulelink CLI for real, in a throwaway project, to see a change working beyond the unit tests. Use before saying a CLI, check, rules or Remote change is done.
---

# Verify a change by running it

`scripts/check.sh` says the tests pass. This skill shows the change doing what it should.

## 1. Build

```sh
cargo build -q -p rulelink-cli
B="$PWD/target/debug/rulelink"
```

## 2. A local project, in a temporary folder

Never run these in the repository itself: `init` writes `rulelink.toml` and `rules/`.

```sh
cd "$(mktemp -d)" && git init -q
"$B" init                     # wrote rulelink.toml and rules/rules.json, exit 0
"$B" doctor                   # both files valid, exit 0
"$B" rules add --title "Refunds need approval" --statement "A refund above 100 EUR needs a manager."
                              # Created RULE-001 (proposed)
printf '// @rule RULE-001\nfn refund() {}\n// @rule RULE-999\nfn other() {}\n' > lib.rs
"$B" where RULE-001           # lib.rs:1
"$B" check; echo "exit=$?"    # error RL001 for RULE-999, warning RL005 for RULE-001, exit=1
```

A citation is `@rule <ID>` in a comment; a bare ID is not read. `check` exits 1 when there is an
error Finding: that is the expected result above, not a failure of the step.

Then run the command your change touches, in the same folder, and compare its output and exit
code with what the issue or the documentation says.

## 3. A Remote project

There is no real Remote to run against. The e2e suite starts a fake Remote that follows the
published contract (`tests/e2e/tests/support/fake_remote.rs`):

```sh
cargo test -q -p rulelink-e2e --test remote --test remote_auth
```

To see a command against it, add a test next to the existing ones rather than calling a server
by hand. Never point the CLI at a real Remote or use a real token.

## 4. Report

Say which commands you ran, their output and exit codes, and anything that differed from the
expected result. If a step could not run, say why instead of skipping it.
