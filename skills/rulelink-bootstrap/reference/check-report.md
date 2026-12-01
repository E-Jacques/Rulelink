<!-- Generated from docs/public/concepts/findings.md and docs/public/cli/check.md by `cargo xtask skills-lint --write`. Do not edit. -->

# `rulelink check` report

Run `rulelink check --format json` from the project root. It checks the whole project. An `error` makes it fail; a `warning` does not. A later version may add codes: rely on `severity` and `message` for a code not listed here.

## Fields

| field | value |
| --- | --- |
| `schema` | The version of the report: `rulelink/check-report/v1`. |
| `findings` | The Findings, in the same order as the human report. Empty when there are none. |
| `findings[].code` | The code of the Finding, such as `RL001`. |
| `findings[].name` | Its name, as used to change its level. |
| `findings[].severity` | `error` or `warning`. No other value is added within `v1`. |
| `findings[].message` | One sentence saying what is wrong. |
| `findings[].rule` | The Identifier the Finding is about. Optional: left out if there is none. |
| `findings[].file` | The file of the Annotation, otherwise the rules file. Optional. |
| `findings[].line` | The line at fault in `file`, from 1. Optional: left out when no line is known. |
| `totals.errors` | How many Findings are errors. |
| `totals.warnings` | How many Findings are warnings. |

## Findings

| Code | Name | What it means | Default level |
| --- | --- | --- | --- |
| `RL001` | `unknown-reference` | The code cites an Identifier that no Rule has. | `error` |
| `RL002` | `obsolete-reference` | The code cites an `obsolete` Rule. | `warning` |
| `RL004` | `orphan-rule` | A `validated` Rule is cited by no code. | `warning` |
| `RL005` | `unvalidated-reference` | The code cites a Rule that is still `proposed`. | `warning` |
| `RL009` | `retired-reference` | The code cites a `rejected` Rule, or a Retired identifier. | `error` |
| `RL003` | `duplicate-id` | Two or more Rules share an Identifier. | `error` |
| `RL100` | `invalid-shape` | The file is valid JSON of the wrong shape. | `error` |
| `RL101` | `invalid-identifier` | An Identifier does not follow the grammar. | `error` |
| `RL102` | `reused-retired-id` | A `proposed` or `validated` Rule has an Identifier listed as retired. | `error` |
| `RL103` | `unknown-related` | `related` names a Rule that is not in the file. | `warning` |
| `RL105` | `empty-field` | A required field is empty or holds only spaces. | `error` |
| `RL106` | `not-canonical` | The file is not in Canonical form. | `warning` |

## Exit codes

| code | meaning |
| --- | --- |
| `0` | No error Finding. There may be warnings. |
| `1` | At least one error Finding, in the code or in the rules file. |
| `2` | A value or the configuration is invalid. Nothing ran. |
| `3` | The rules file is missing or unreadable, is not valid JSON or has an unsupported `format`. |
| `10` | Unexpected internal error. |
