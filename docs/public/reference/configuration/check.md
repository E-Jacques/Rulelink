---
title: Check configuration reference
description: Find the type, default, accepted values and an example for each key of the check section.
sidebar:
  label: Check
---

# Check configuration reference

The `[check]` section sets the level of each Finding. It is optional.

| Key      | Type    | Required | Default                           |
| -------- | ------- | -------- | --------------------------------- |
| `levels` | section | no       | the default level of each Finding |

With a [`[remote]`](remote.md) section, `[check.levels]` is an error: the Remote holds it.

## check.levels

The level of each [Finding](../../concepts/findings.md) that you want to change. Without it, every Finding keeps its default level.

- **Type:** section. Each key is the name of a Finding and each value is a level.
- **Required:** no
- **Accepted levels:** `"error"`, `"warning"` and `"off"`. Write the level in quotes.
- **Default:** the default level of each Finding, as listed in [Findings](../../concepts/findings.md). `RL001` is a `warning` while the Source has no Rules. See [while you have no Rules](../../concepts/findings.md#while-you-have-no-rules).

```toml
[check.levels]
orphan-rule = "error"
unvalidated-reference = "off"
```

You can set these Findings:

| Name                    | Code    |
| ----------------------- | ------- |
| `unknown-reference`     | `RL001` |
| `obsolete-reference`    | `RL002` |
| `orphan-rule`           | `RL004` |
| `unvalidated-reference` | `RL005` |
| `retired-reference`     | `RL009` |
| `unknown-related`       | `RL103` |
| `not-canonical`         | `RL106` |

`duplicate-id`, `invalid-shape`, `invalid-identifier` and `empty-field` are always errors. Setting one of them to `warning` or `off` is an error. A name that is not a Finding is also an error. For the rules, see [change a level](../../concepts/findings.md#change-a-level).

## Related

- [Overview](README.md)
- [Findings](../../concepts/findings.md)
- [`rulelink check`](../../cli/check.md)
