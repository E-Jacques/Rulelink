# `rulelink check` report

`rulelink check` scans the whole project. Run it from the project root:

```bash
rulelink check --format json
```

```json
{
  "schema": "rulelink/check-report/v1",
  "findings": [
    {
      "code": "RL001",
      "name": "unknown-reference",
      "severity": "error",
      "message": "RULE-099 is not a Rule of this project",
      "rule": "RULE-099",
      "file": "src/billing.rs",
      "line": 42
    }
  ],
  "totals": { "errors": 1, "warnings": 0 }
}
```

- `severity` is `error` or `warning`. Fix every `error`. Report the `warning`s in your summary.
- `rule`, `file` and `line` are left out when they do not apply. `file` is the Annotation, or the rules file for a Finding about a Rule or the file itself.
- An unknown `code` may appear in a later version: rely on `severity` and `message`.

## What to do with each Finding

| Code            | What it means                                  | What you do                                                                                           |
| --------------- | ---------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `RL001`         | The code cites an Identifier no Rule has.      | Fix the typo, or remove the Annotation. Never invent a Rule to match it.                             |
| `RL002`         | The code cites an `obsolete` Rule.             | Move the Annotation to the replacement the message names, or remove it.                              |
| `RL004`         | A `validated` Rule is cited by no code.        | If you wrote its code, annotate it. Otherwise report it.                                              |
| `RL005`         | The code cites a `proposed` Rule.              | Report it. Only a person can approve the Rule.                                                        |
| `RL009`         | The code cites a `rejected` or retired Rule.   | Remove the Annotation.                                                                                |
| `RL003`, `RL100`, `RL101`, `RL102`, `RL103`, `RL105` | The rules file is broken or inconsistent. | Report it to the person. Do not edit the rules file. |
| `RL106`         | The rules file is not in Canonical form.       | Report it, and tell the person to run `rulelink rules format`.                                        |

## Exit codes

| Code | Meaning                                                              |
| ---- | -------------------------------------------------------------------- |
| `0`  | No error. There may be warnings.                                     |
| `1`  | At least one error Finding.                                          |
| `2`  | A value you passed, or the configuration, is invalid. Read the message: fix your command, or report a configuration problem to the person. |
| `3`  | The rules file is missing or unreadable. Report it to the person.    |
| `10` | Unexpected internal error. Report it to the person.                  |
