---
title: rulelink explain
description: Show a Rule with every field it stores and the places in your code that cite it.
since: 0.1.0
---

# rulelink explain

Shows a Rule with every field it stores, then the places in your code that cite it, so you understand what that code is for. Run it from the project root. To list only the places, use [`rulelink where`](where.md).

## Example

```bash
rulelink explain RULE-042
```

Prints the Identifier, status and title, one line per field the Rule stores, then the citing places sorted by file then line:

```text
RULE-042  validated  VAT is rounded per line
Statement: VAT is computed and rounded on each invoice line.
Applications: billing, shop
Module: pricing
Covered: domestic sales
Excluded: exports
Origin: jira PROJ-12 https://jira.example.com/PROJ-12
Related: RULE-007, RULE-010

Cited by:
src/pricing.rs:12
tests/pricing_test.rs:40
```

A field the Rule does not store is left out. Each field stays on one line: a line break or other control character in a value or a file name is printed escaped, as `\n` for example. What counts as an Annotation, and which files are scanned, is described in [Specify Rules in code](../concepts/specify-rules-in-code.md).

An Identifier needs a distinct answer when the Rule is not in use:

- A Rule that no Annotation cites ends with `RULE-042 is not cited by any code` instead of the citing places.
- An `obsolete` or `rejected` Rule adds `RULE-042 is obsolete: its Identifier is retired` after its title, and `Superseded by: RULE-050` if it records a replacement. The places that still cite it follow.
- A Retired identifier that no Rule in the rules file has prints `RULE-042 is retired`, then the places that still cite it, if any.
- Any other Identifier that is not in the rules file stops the command with an error that names it.

The command also stops, with exit code `3`, if several Rules have the Identifier. [`rulelink check`](check.md) reports it, and [Findings](../concepts/findings.md) explains how to repair it.

## Arguments

| name   | description                                  | example    |
| ------ | -------------------------------------------- | ---------- |
| `<id>` | Names the Identifier of the Rule to explain. | `RULE-042` |

## Exit codes

| code | meaning                                                                                 |
| ---- | --------------------------------------------------------------------------------------- |
| `0`  | The command succeeded.                                                                  |
| `2`  | A value or the configuration is invalid. Nothing was changed.                           |
| `3`  | The rules file is missing, unreadable or invalid, or several Rules have the Identifier. |
| `10` | Unexpected internal error.                                                              |

## See also

- [`rulelink where`](where.md)
- [`rulelink rules search`](rules-search.md)
- [Specify Rules in code](../concepts/specify-rules-in-code.md)
- [Manage a Rule's lifecycle](../guides/manage-a-rule-lifecycle.md)
