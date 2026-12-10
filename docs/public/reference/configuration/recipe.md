---
title: Recipe configuration reference
description: Find how the recipe section of rulelink.toml holds the settings of each Recipe.
sidebar:
  label: Recipe
---

# Recipe configuration reference

The `[recipe]` section holds one table per Recipe that has settings, named after the Recipe's identifier. It is optional.

```toml
[recipe.jira-import]
url = "https://acme.atlassian.net"
```

- Each Recipe receives only its own table, and checks it when it runs: a wrong setting of `jira-import` does not stop `rulelink check` or another Recipe.
- A table whose name is not a Recipe of this version is an error for every command, with the closest name suggested. A name starting with `x-` is accepted and ignored.
- Answers to Questions are never set here: give them with `--answer`, or in the terminal.

The settings of each Recipe are on its page:

| Recipe                                                   | Settings                             |
| -------------------------------------------------------- | ------------------------------------ |
| [`file-import`](../recipes/file-import.md)               | none                                 |
| [`jira-import`](../recipes/jira-import.md)               | `url`, `edition`, `pattern`          |
| [`jira-ticket-import`](../recipes/jira-ticket-import.md) | `url`, `board`, `edition`, `pattern` |

## Related

- [Overview](README.md)
- [Recipes](../../concepts/recipes.md)
- [`rulelink recipe exec`](../../cli/recipe-exec.md)
