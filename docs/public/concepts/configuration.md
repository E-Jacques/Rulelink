---
title: Configuration
description: Learn what you can set in rulelink.toml and what happens when something in it is wrong.
---

# Configuration

[`rulelink init`](../cli/init.md) creates `rulelink.toml` at the root of your project. Every other command reads it.

## What you can set

```toml
version = 1

[source]
kind = "json"
path = "rules/rules.json"

[rules]
prefix = "RULE"

[scan]
exclude = ["vendor/"]

[check.levels]
orphan-rule = "error"
```

- `version`, `[source]` and `[rules]` are required.
- The keys of `[source]` other than `kind` depend on the kind. With `kind = "json"`, `path` is required: a relative path inside the project, without `..`.
- `[scan]` is optional. `exclude` lists files the code scan skips, in `.gitignore` syntax. See [which files are scanned](specify-rules-in-code.md#which-files-are-scanned).
- `[check]` is optional. See [how to change a level](findings.md#change-a-level).

For the type, default and accepted values of every setting, see the [configuration reference](../reference/configuration/README.md).

## Mistakes in rulelink.toml

Every command that reads `rulelink.toml` checks all of it first, even the settings it does not use. If something is wrong, the command changes nothing, prints the problem on the error output and exits with code 2.

## Who checks what

Rulelink checks the file as a whole. It reads the TOML, then the `version`, then the sections it owns: `[rules]` and `[check]`. Each of these has its own rules for what is valid. They are listed in the [configuration reference](../reference/configuration/README.md).

Rulelink does not check the settings of an adapter. The adapter that you choose checks its own section:

- The Storage adapter named by `source.kind` checks the other keys of `[source]`. With `kind = "json"`, the [JSON adapter](../reference/configuration/adapters/json.md) checks `path`.
- The scanner checks the keys of `[scan]`.
- Each Recipe checks its own table, `[recipe.<id>]`, when you run it with [`rulelink recipe exec`](../cli/recipe-exec.md). A wrong setting of one Recipe stops only that Recipe. Rulelink itself only refuses a table whose name is no Recipe.

Each adapter decides what is valid in its section and what the message says. Rulelink only reports what the adapter finds, together with the other problems. If `source.kind` is wrong, no adapter is chosen, so the other keys of `[source]` are not checked.

## What is accepted

Two kinds of names are accepted without a check:

- A name that starts with `x-`, in any section. Use it for your own notes or for other tools. Rulelink ignores it.
- The `[adapters]` section. Rulelink does not look inside it.

```toml
x-owner = "payments team"

[check.levels]
x-note = "why orphan Rules are errors"
```

## Unknown sections and keys

Everything else that Rulelink or the chosen adapter does not know is an error. If you write `excludes` instead of `exclude`, the message names the key with its section, and suggests the closest known one:

```text
rulelink: configuration error: invalid rulelink.toml: unknown section or key `scan.excludes`; did you mean `scan.exclude`?
```

A top-level name that itself contains a dot is shown in double quotes, so that you can tell it from a key of a section. To keep a name that is not known, start it with `x-`.

## Several problems at once

The message lists every problem found. For example, if you write `prefx` instead of `prefix` under `[rules]`:

```text
rulelink: configuration error: invalid rulelink.toml:
  - missing `rules.prefix`
  - unknown section or key `rules.prefx`; did you mean `rules.prefix`?
```

Two mistakes hide the others until you fix them: a file that is not valid TOML, and a missing or unsupported `version`. If `source.kind` is wrong, the other keys of `[source]` are not checked. When `version` or `source.kind` is missing because it is misspelled, the message names the misspelled key too.
