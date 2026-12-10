---
title: rulelink rules edit
description: Change a proposed Rule and keep its Identifier.
since: 0.1.0
---

# rulelink rules edit

Changes a `proposed` Rule and keeps its Identifier, so you can reword a Rule during review without editing the rules file by hand. Only the options you pass change; the other fields stay as they are. Run it from the project root.

Only `proposed` Rules can be edited. To change the meaning of a `validated` Rule, [make it obsolete](rules-obsolete.md) and [add](rules-add.md) a new one.

## Example

```bash
rulelink rules edit RULE-001 --title "Line-level VAT rounding" --covered "B2B invoices" --covered "B2C invoices"
```

## Arguments

| name   | description                               | example    |
| ------ | ----------------------------------------- | ---------- |
| `<id>` | Names the Identifier of the Rule to edit. | `RULE-001` |

## Options

Pass at least one. A repeatable option replaces the whole list: `--covered "B2C invoices"` on a Rule that covers `B2B invoices` leaves only `B2C invoices`. A field cannot be cleared.

| name          | description                                                                      | example                                  |
| ------------- | -------------------------------------------------------------------------------- | ---------------------------------------- |
| `--title`     | Sets the short title of the Rule (1 to 120 characters).                          | `--title "Line-level VAT rounding"`      |
| `--statement` | Sets the statement of the Rule.                                                  | `--statement "VAT is rounded per line."` |
| `--app`       | Names an application the Rule applies to. Repeat it for several.                 | `--app billing`                          |
| `--module`    | Sets the functional module of the Rule.                                          | `--module "VAT calculation"`             |
| `--covered`   | Names a case the Rule covers. Repeat it for several.                             | `--covered "B2B invoices"`               |
| `--excluded`  | Names a case the Rule explicitly excludes. Repeat it for several.                | `--excluded "Non-EU export invoices"`    |
| `--related`   | Names a related Rule. It must exist and not be this Rule. Repeat it for several. | `--related RULE-002`                     |

Values are checked as in [`rulelink rules add`](rules-add.md): any language, line breaks and tabs allowed, no other control character, and a Windows line break (`\r\n`) is stored as `\n`. The command stops without changing anything if the Rule does not exist or is not `proposed`, if no option is given, or if a value is empty, repeated, holds a control character, is too long, or names a related Rule that does not exist.

If every value you pass is already stored, the command says so and leaves the rules file as it is.

A changed statement is what the [`file-import`](../reference/recipes/file-import.md) Recipe compares from then on: importing the same proposals file again proposes the old statement as a new Rule.

It also stops, with exit code `3`, if several Rules have the Identifier. [`rulelink check`](check.md) reports it, and [Findings](../concepts/findings.md) explains how to repair it.

## Exit codes

| code | meaning                                                                                      |
| ---- | -------------------------------------------------------------------------------------------- |
| `0`  | The command succeeded.                                                                       |
| `2`  | A value or the configuration is invalid. Nothing was changed.                                |
| `3`  | The rules file is missing, unreadable or invalid, or cannot be written. Nothing was changed. |
| `10` | Unexpected internal error.                                                                   |

## See also

- [`rulelink rules add`](rules-add.md)
- [`rulelink rules approve`](rules-approve.md)
- [`rulelink rules obsolete`](rules-obsolete.md)
- [Manage a Rule's lifecycle](../guides/manage-a-rule-lifecycle.md)
