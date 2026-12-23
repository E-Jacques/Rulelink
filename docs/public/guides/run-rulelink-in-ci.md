---
title: Run Rulelink in CI
description: Learn how to make your CI fail on error Findings or a badly laid out rules file.
---

# Run Rulelink in CI

You can run `rulelink` in your CI workflow, like any other command. The build fails when the command exits with a code other than `0`. This guide shows a job that checks your Rules and their links to your code, and keeps the rules file in Canonical form so independent edits do not collide.

## Before you start

- A project with a Source, created by [`rulelink init`](../cli/init.md).
- A CI job where the `rulelink` command is installed. Run the steps below after that step.

## Read the exit code

Every `rulelink` command ends with an exit code. `0` means it succeeded. `2` means a value or the configuration is invalid. `3` means the rules file is missing, unreadable or invalid, or cannot be written. For `check`, a rules file of the wrong shape is a Finding instead, with exit code `1`. `10` is an unexpected error. A CI system stops the job on any code other than `0`, so a missing rules file already fails the build.

```bash
rulelink rules list
```

## Check your Rules and your code

[`rulelink check`](../cli/check.md) checks the rules file, then scans the whole project. It exits with `1` when there is at least one error Finding, so the job fails. Warnings do not fail it.

```bash
rulelink check
```

To fail the build on a warning too, raise its level in `rulelink.toml`. See [Findings](../concepts/findings.md).

## Fail when the rules file is not in Canonical form

When the rules file stays in [Canonical form](../concepts/rule-format.md#source-file), two people can edit different Rules without a Git conflict. `check` reports a file that is not in it as a warning, `RL106`. To fail the job, raise it to `error` in `rulelink.toml`:

```toml
[check.levels]
not-canonical = "error"
```

When the job fails on `RL106`, run [`rulelink rules format`](../cli/rules-format.md) on your machine and commit the result.

Canonical form uses LF line endings. If Git converts them to CRLF when it checks out the project, as it often does on Windows, add this line to `.gitattributes`, with the path of your rules file:

```text
rules/rules.json text eol=lf
```

## Put it in a GitHub Actions workflow

This job runs `rulelink check`. Add the step that installs `rulelink` where marked by the comment line, using the method that suits your runner.

```yaml
name: rules
on: [pull_request]

jobs:
  rules:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      # Install the rulelink command here.
      - name: Check the Rules and the code
        run: rulelink check
```

## Use a Remote

If `rulelink.toml` names a [Remote](../remote/README.md), the job must authenticate to it. Ask the administrator of your Remote whether it accepts the identity of your CI jobs. If it does, you store no secret.

### With the identity of the job

On GitHub Actions, give the job the permission `id-token: write`. Rulelink does the rest:

```yaml
name: rules
on: [pull_request]

permissions:
  contents: read
  id-token: write

jobs:
  rules:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      # Install the rulelink command here.
      - name: Check the Rules and the code
        run: rulelink check
```

By default, GitHub does not give this permission to a pull request from a fork, so the job of a fork cannot use the Remote.

On GitLab CI/CD, ask for the token in `RULELINK_ID_TOKEN`, with the `url` of `[remote]`, without a trailing `/`, as its audience:

```yaml
rules:
  id_tokens:
    RULELINK_ID_TOKEN:
      aud: https://rules.acme.io
  script:
    - rulelink check
```

Another CI works the same way if it can put an OpenID Connect token with that audience in `RULELINK_ID_TOKEN`. See [Authentication](../remote/authentication.md#identity-of-a-ci-job).

### With a technical token

Give the job a technical token in `RULELINK_TOKEN`, and the URL of the Remote it is for in `RULELINK_TOKEN_URL`. Keep the token in the secret store of your CI:

```yaml
      - run: rulelink check
        env:
          RULELINK_TOKEN: ${{ secrets.RULELINK_TOKEN }}
          RULELINK_TOKEN_URL: https://rules.acme.io
```

Rulelink sends the token only to the Remote `RULELINK_TOKEN_URL` names. The token wins over the identity of the job.

### What the job sends

`check` sends its report to the Remote. If the send fails, `check` warns and keeps its exit code. Exit code `4` means the Remote could not be used: the message on the error output says why.

## Next steps

- [`rulelink check`](../cli/check.md)
- [`rulelink rules format`](../cli/rules-format.md)
- [Rule format](../concepts/rule-format.md)
- [Find and relate Rules](find-and-relate-rules.md)
