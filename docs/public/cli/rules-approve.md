---
title: rulelink rules approve
description: Mark a proposed Rule as validated once a human has reviewed it.
since: 0.1.0
---

# rulelink rules approve

Marks a `proposed` Rule as `validated`, meaning a human has reviewed and accepted it. Run it from the project root. The command stops without changing anything if the Rule does not exist or is not `proposed`.

It also stops, with exit code `3`, if several Rules have the Identifier, or if the Identifier is listed as retired in the rules file. [`rulelink check`](check.md) reports both, and [Findings](../concepts/findings.md) explains how to repair them. A Rule whose Identifier is listed as retired can also be [rejected](rules-reject.md).

## Example

```bash
rulelink rules approve RULE-001
```

## Arguments

| name   | description                                  | example    |
| ------ | -------------------------------------------- | ---------- |
| `<id>` | Names the Identifier of the Rule to approve. | `RULE-001` |

## Exit codes

| code | meaning                                                                                      |
| ---- | -------------------------------------------------------------------------------------------- |
| `0`  | The command succeeded.                                                                       |
| `2`  | A value or the configuration is invalid. Nothing was changed.                                |
| `3`  | The rules file is missing, unreadable or invalid, or cannot be written. Nothing was changed. |
| `10` | Unexpected internal error.                                                                   |

## See also

- [`rulelink rules add`](rules-add.md)
- [`rulelink rules reject`](rules-reject.md)
