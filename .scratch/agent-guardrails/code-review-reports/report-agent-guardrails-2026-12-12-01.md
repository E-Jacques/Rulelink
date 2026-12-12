---
issue: none (branch chore/agent-guardrails, from the retro of the #99-#104 stack)
date: 2026-12-12
counter: 01
branch: chore/agent-guardrails
base: 5e34fd3
---

# Code review report: agent guardrails

Three passes: the whole branch, then each round of fixes.

## Summary

| severity | count |
| -------- | ----- |
| critical | 0     |
| high     | 6     |
| minor    | 2     |

## Findings

| #   | severity | category       | location                              | description                                                                                                                                                                                   | fixed | blocks |
| --- | -------- | -------------- | ------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----- | ------ |
| 1   | high     | bug            | `.claude/hooks/no-shared-stash.sh:14` | The stash guard only saw a command at line start or after `;&\|(`, so `{ … }`, `if`, `bash -c`, backticks, `env X=1` and `-C "my dir"` slipped past; it now refuses any `git` + `stash`.      | yes   | none   |
| 2   | high     | error-handling | `.claude/hooks/no-shared-stash.sh:9`  | Without `jq` or `grep -P` the hook exited with a code other than 2, which lets every call through; it now refuses, naming what to install.                                                    | yes   | none   |
| 3   | high     | bug            | `.moon/workspace.yml:22`              | The pre-push hook ran moon's cached `lint`, whose inputs miss `clippy.toml`, the workspace lints and dependency crates; the hook now runs cargo, and the tasks take those files as inputs.    | yes   | none   |
| 4   | high     | bug            | `.claude/hooks/no-shared-stash.sh:27` | A backslash line continuation split `git` from `stash` across lines read one at a time; continued lines are now joined.                                                                       | yes   | none   |
| 5   | high     | error-handling | `.claude/hooks/no-shared-stash.sh:27` | A grep error (exit 2) read as "no match" and let the call through; every step's failure now refuses.                                                                                          | yes   | none   |
| 6   | high     | bug            | `.claude/hooks/no-shared-stash.sh:33` | `git stash show -p stash@{1}` was refused: the entry reference counted as a changing `stash`; entry references are now dropped before the check.                                              | yes   | none   |
| 7   | minor    | boundary       | `.claude/hooks/no-shared-stash.sh:26` | An option value with spaces (`--git-dir="a b"`, `my\ dir`) hid the command; quotes and backslashes are now dropped before matching.                                                           | yes   | none   |
| 8   | minor    | boundary       | `.claude/hooks/no-shared-stash.sh:27` | Indirection (an alias in `-c`, `$g stash`, `'stash'`, `sta\sh`) hid the command; all of these name both words and are now refused. A command built to evade it still can: the header says so. | yes   | none   |

## Review passes

Correctness: `code-review` at level medium, three times: on the branch, on the first fixes (`527f7a2..6903103`), on the hook rewrite (`6903103..ad2a4ea`). The last fix, `e83a7be`, is covered by the 40 cases run against the hook, not by a fourth pass. Design: not run, because each guardrail was chosen by the user in the retro.

## Refactor considered

The stash hook was rewritten from matching the shape of a stash command to refusing any command that names both words, after two passes found new shapes each time.
