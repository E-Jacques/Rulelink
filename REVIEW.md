# Reviewing a pull request

A merge to `main` publishes to crates.io, and a published version can't be removed. Failure here
means one of these:

- a wrong or unintended publish: a version, `publish` flag or release config that changed
  without the pull request saying so;
- a check made weaker: a change to `scripts/check.sh`, `tests/acceptance/`, `.claude/`,
  `.github/`, `xtask/` or an existing test that makes it pass more easily;
- behaviour that changed when the pull request says it should not (a refactor), or a command
  whose output no longer matches the documentation in `docs/public`;
- a secret, a token or a real Remote URL in the code or the tests.

Rules for the review:

- Every finding names a file and a line, and says what goes wrong and when.
- Skip what CI already checks: formatting, clippy, the tests, the schemas, the docs links.
- At most five nits. Put the findings that matter first.
