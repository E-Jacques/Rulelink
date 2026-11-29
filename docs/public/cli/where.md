---
title: rulelink where
description: List the places in your code that cite a Rule.
since: 0.1.0
---

# rulelink where

Lists the places in your code that cite a Rule, one `file:line` per Annotation, tests included. Run it from the project root. What counts as an Annotation, and which files are scanned, is described in [Specify Rules in code](../concepts/specify-rules-in-code.md).

## Example

```bash
rulelink where RULE-042
```

Prints, sorted by file then line:

```text
src/pricing.rs:12
tests/pricing_test.rs:40
```

A control character in a file name is printed escaped, so each location stays on one line.

An Identifier needs a distinct answer when there is no code to list:

- A Rule that no Annotation cites prints `RULE-042 is not cited by any code`.
- An `obsolete` or `rejected` Rule prints `RULE-042 is obsolete: its Identifier is retired`, then the locations that still cite it, if any.
- A Retired identifier that no Rule in the Source has prints `RULE-042 is retired`, then the locations that still cite it, if any.
- Any other Identifier that is not in the Source stops the command with an error that names it.

The command also stops, with exit code `3`, if several Rules have the Identifier. [`rulelink check`](check.md) reports it, and [Findings](../concepts/findings.md) explains how to repair it.

To see the Rule itself with the same places, use [`rulelink explain`](explain.md).

## Arguments

| name   | description                                   | example    |
| ------ | --------------------------------------------- | ---------- |
| `<id>` | Names the Identifier of the Rule to look for. | `RULE-042` |

## Exit codes

| code | meaning                                                                                 |
| ---- | --------------------------------------------------------------------------------------- |
| `0`  | The command succeeded.                                                                  |
| `2`  | A value or the configuration is invalid. Nothing was changed.                           |
| `3`  | The rules file is missing, unreadable or invalid, or several Rules have the Identifier. |
| `10` | Unexpected internal error.                                                              |

## See also

- [`rulelink explain`](explain.md)
- [`rulelink rules list`](rules-list.md)
- [`rulelink rules search`](rules-search.md)
- [Specify Rules in code](../concepts/specify-rules-in-code.md)
