---
title: JSON adapter configuration reference
description: Find the type, default, accepted values and an example for each key of the JSON adapter.
sidebar:
  label: JSON
---

# JSON adapter configuration reference

The JSON adapter keeps your Rules in one JSON file. It reads the file to list and check your Rules, and writes it when you add, edit or change the state of a Rule. You choose it with `kind = "json"` in the [`[source]`](../source.md) section of `rulelink.toml`.

| Key           | Type | Required | Default |
| ------------- | ---- | -------- | ------- |
| `source.path` | text | yes      | none    |

## source.path

The JSON file that holds your Rules.

- **Type:** text
- **Required:** yes
- **Accepted values:** a relative path, from the root of your project, that stays inside the project. It must not be empty, must not be absolute and must not contain `..`.

```toml
[source]
kind = "json"
path = "rules/rules.json"
```
