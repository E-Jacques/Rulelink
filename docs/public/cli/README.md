---
title: CLI reference
description: Find the page of every rulelink command.
since: 0.1.0
---

# CLI reference

One page per `rulelink` command.

- [`rulelink init`](init.md)
- [`rulelink rules add`](rules-add.md)
- [`rulelink rules edit`](rules-edit.md)
- [`rulelink rules list`](rules-list.md)
- [`rulelink rules search`](rules-search.md)
- [`rulelink rules approve`](rules-approve.md)
- [`rulelink rules reject`](rules-reject.md)
- [`rulelink rules obsolete`](rules-obsolete.md)
- [`rulelink rules format`](rules-format.md)
- [`rulelink recipe exec`](recipe-exec.md)
- [`rulelink where`](where.md)
- [`rulelink explain`](explain.md)
- [`rulelink context`](context.md)
- [`rulelink check`](check.md)
- [`rulelink doctor`](doctor.md)
- [`rulelink lsp`](lsp.md)
- [`rulelink login`](login.md)
- [`rulelink logout`](logout.md)

## Global options

Every command accepts these options.

| name              | description                                                              | example     |
| ----------------- | ------------------------------------------------------------------------ | ----------- |
| `--verbose`, `-v` | Says on the error output which credentials a command used for the Remote. | `--verbose` |

## Exit codes

With a [Remote](../remote/README.md), every command that reads or writes it can also end with code `4`: the Remote cannot be reached and no state was read before, refuses the credentials or the request, does not do what the command is for, or sends a setting this version cannot understand. The message says which.
