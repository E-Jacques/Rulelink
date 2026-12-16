---
title: Rules configuration reference
description: Find the type, default, accepted values and an example for each key of the rules section.
sidebar:
  label: Rules
---

# Rules configuration reference

The `[rules]` section sets how Rulelink names your Rules. It is required.

| Key      | Type | Required | Default |
| -------- | ---- | -------- | ------- |
| `prefix` | text | yes      | none    |

With a [`[remote]`](remote.md) section, `rules.prefix` is an error: the Remote holds it.

## rules.prefix

The prefix of the Identifiers that Rulelink gives to new Rules. With the prefix `BR`, the first Rule is `BR-001`.

- **Type:** text
- **Required:** yes
- **Accepted values:** an upper-case letter, then upper-case letters, digits or `_`. `RULE`, `BR` and `PRICING_V2` are valid. `rule`, `2BR` and `BR-` are not.

```toml
[rules]
prefix = "BR"
```

The prefix applies to new Rules only. Rules that already exist keep their Identifier.

## Related

- [Overview](README.md)
- [Configuration](../../concepts/configuration.md)
- [`rulelink init`](../../cli/init.md)
