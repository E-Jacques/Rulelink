---
title: Configuration reference
description: Find every top-level setting of rulelink.toml and the page that describes it.
sidebar:
  label: Overview
---

# Configuration reference

`rulelink.toml` sits at the root of your project. This page lists its top-level settings. Each section has its own page with the type, default, accepted values and an example of every key. For what is valid, what is accepted and who checks it, see [Configuration](../../concepts/configuration.md#who-checks-what).

| Setting   | Type    | Required | Default                           | Details             |
| --------- | ------- | -------- | --------------------------------- | ------------------- |
| `version` | integer | yes      | none                              | [version](#version) |
| `remote`  | section | no       | none: the Source is local         | [remote](remote.md) |
| `source`  | section | yes, without `remote` | none                 | [source](source.md) |
| `scan`    | section | no       | `exclude = []` (skip nothing)     | [scan](scan.md)     |
| `rules`   | section | yes, without `remote` | none                 | [rules](rules.md)   |
| `check`   | section | no       | the default level of each Finding | [check](check.md)   |
| `recipe`  | section | no       | no settings for any Recipe        | [recipe](recipe.md) |

```toml
version = 1

[source]
kind = "json"
path = "rules/rules.json"

[scan]
exclude = ["vendor/"]

[rules]
prefix = "RULE"

[check.levels]
orphan-rule = "error"
```

With a `[remote]` section, the Rules, their prefix and the levels of the Findings live on the [Remote](../../remote/README.md): `[source]`, `rules.prefix` and `[check.levels]` are then errors.

```toml
version = 1

[remote]
url = "https://rules.acme.io"
tenant = "acme"
project = "payments"
```

## version

The version of the file format.

- **Type:** integer
- **Required:** yes
- **Accepted values:** `1`

```toml
version = 1
```

Any other number, and any value that is not a number, is an error. So is a missing `version`.

## Related

- [Configuration](../../concepts/configuration.md)
- [Adapters](adapters/README.md)
- [Findings](../../concepts/findings.md)
