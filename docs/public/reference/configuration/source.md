---
title: Source configuration reference
description: Find the type, default, accepted values and an example for each key of the source section.
sidebar:
  label: Source
---

# Source configuration reference

The `[source]` section says where your Rules are stored. It is required.

| Key    | Type | Required | Default |
| ------ | ---- | -------- | ------- |
| `kind` | text | yes      | none    |

The other keys of `[source]` depend on `kind`. Each [adapter](adapters/README.md) documents its own keys.

With a [`[remote]`](remote.md) section, `[source]` is an error: the Remote holds it.

## source.kind

The kind of storage that holds your Rules. It decides which other keys `[source]` accepts.

- **Type:** text
- **Required:** yes
- **Accepted values:** `"json"`. See [JSON](adapters/json.md).

```toml
[source]
kind = "json"
path = "rules/rules.json"
```

A kind that Rulelink does not know is an error.

## Related

- [Overview](README.md)
- [Adapters](adapters/README.md)
- [Configuration](../../concepts/configuration.md)
