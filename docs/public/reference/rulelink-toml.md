---
title: rulelink.toml reference
description: Find the type, default, accepted values and an example for each core setting of rulelink.toml.
---

# rulelink.toml reference

This page lists every core setting of `rulelink.toml`. Core settings do not depend on how your Rules are stored or how your code is scanned. For an overview, and for what happens when a setting is wrong, see [Configuration](../concepts/configuration.md).

Some settings belong to a Storage adapter or a Scanner adapter:

- The other keys of `[source]` belong to the storage adapter. See [JSON Source settings](source-json.md).
- `[scan]` belongs to the scanner adapter. See [Code scan settings](scan-fs.md).

## Overview

| Setting        | Type    | Required | Default                           |
| -------------- | ------- | -------- | --------------------------------- |
| `version`      | integer | yes      | none                              |
| `source.kind`  | text    | yes      | none                              |
| `rules.prefix` | text    | yes      | none                              |
| `check.levels` | section | no       | the default level of each Finding |

[`rulelink init`](../cli/init.md) writes `version`, `source.kind` and `rules.prefix` for you, so a new file already has a value for each required setting.

## version

The version of the file format.

- **Type:** integer
- **Required:** yes
- **Accepted values:** `1`

```toml
version = 1
```

Any other number, and any value that is not a number, is an error. So is a missing `version`.

## source.kind

The kind of storage that holds your Rules. It decides which other keys `[source]` accepts.

- **Type:** text
- **Required:** yes
- **Accepted values:** `"json"`

```toml
[source]
kind = "json"
path = "rules/rules.json"
```

A kind that Rulelink does not know is an error. If `source.kind` is wrong, Rulelink does not check the other keys of `[source]`.

## rules.prefix

The prefix of the Identifiers that Rulelink gives to new Rules. With the prefix `BR`, the first Rule is `BR-001`.

- **Type:** text
- **Required:** yes
- **Accepted values:** an upper-case letter, then upper-case letters, digits or `_`. `RULE`, `BR` and `PRICING_V2` are valid. `rule`, `2BR` and `BR-` are not.
- **Default when you run `init`:** `RULE`. Use [`--id-prefix`](../cli/init.md) to choose another one.

```toml
[rules]
prefix = "BR"
```

The prefix applies to new Rules only. Rules that already exist keep their Identifier.

## check.levels

The level of each [Finding](../concepts/findings.md) that you want to change. The section is optional. Without it, every Finding keeps its default level.

- **Type:** section. Each key is the name of a Finding and each value is a level.
- **Required:** no
- **Accepted levels:** `"error"`, `"warning"` and `"off"`. Write the level in quotes.
- **Default:** the default level of each Finding, as listed in [Findings](../concepts/findings.md). `RL001` is a `warning` while the Source has no Rules. See [while you have no Rules](../concepts/findings.md#while-you-have-no-rules).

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

`duplicate-id`, `invalid-shape`, `invalid-identifier` and `empty-field` are always errors. Setting one of them to `warning` or `off` is an error. A name that is not a Finding is also an error. For the rules, see [change a level](../concepts/findings.md#change-a-level).

## Your own names

A name that starts with `x-` is accepted and ignored. Use it for your own notes or for other tools. The `[adapters]` section is also accepted. Any other unknown section or key is an error. Remove it, or start its name with `x-` to keep it. See [unknown sections and keys](../concepts/configuration.md#unknown-sections-and-keys).

```toml
x-owner = "payments team"
```

## Next steps

- [Configuration](../concepts/configuration.md)
- [JSON Source settings](source-json.md)
- [Code scan settings](scan-fs.md)
- [Findings](../concepts/findings.md)
