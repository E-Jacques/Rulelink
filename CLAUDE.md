@AGENTS.md

# Working in this repository

Run `bash scripts/check.sh` before you say a task is done. It is what CI's `check` job and the
cloud Stop hook run; `moon ci` runs more, but needs moon installed.

- A push to `main` publishes every changed crate to crates.io and tags a release
  (`publish-crates.yml`). A published version can be yanked but never removed, so work on a
  branch and leave merging to a person.
- Do not change `scripts/check.sh`, `tests/acceptance/`, `.claude/` or `.github/` to make a
  check pass: they decide what passing means. If a check is wrong, say so and stop.
- Do not edit existing tests to make a refactor pass unless the task says so: unchanged tests
  are how a refactor shows it kept the behaviour.
- The git stash is shared by every worktree and session (a hook refuses changes to it): set work
  aside with a WIP commit on your own branch.
- Done means: `scripts/check.sh` passes, documentation changed in the same branch as the code,
  and the pull request has the sections of the `create-pull-request` skill.
