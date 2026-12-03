---
title: JSON Source settings
description: Find the type, default, accepted values and an example for each setting of a JSON Source in rulelink.toml.
---

# JSON Source settings

A JSON Source keeps your Rules in one JSON file. You choose it with `kind = "json"` in the `[source]` section of `rulelink.toml`. This page lists the other keys of that section.

The `kind` key itself is a core setting. See the [rulelink.toml reference](rulelink-toml.md#sourcekind).

## Overview

| Setting       | Type | Required | Default |
| ------------- | ---- | -------- | ------- |
| `source.path` | text | yes      | none    |

[`rulelink init`](../cli/init.md) writes `source.path` for you.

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

The file does not need to exist when Rulelink reads `rulelink.toml`. A command that must read a missing file, such as [`rulelink check`](../cli/check.md), prints a source error that names the file and exits with code `3`.

Rulelink reads the path as written. It does not follow symbolic links to check where they lead.

## Other keys

Any other key under `[source]` is an error. A key that starts with `x-` is accepted and ignored. If you misspell `path`, the message names the missing key and suggests the closest known one:

```text
rulelink: configuration error: invalid rulelink.toml:
  - missing `source.path`
  - unknown section or key `source.pth`; did you mean `source.path`?
```

## Next steps

- [rulelink.toml reference](rulelink-toml.md)
- [Configuration](../concepts/configuration.md)
- [The rules file](../concepts/rule-format.md#source-file)
