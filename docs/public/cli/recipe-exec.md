---
title: rulelink recipe exec
description: Run a Recipe by its identifier, answering its Questions in the terminal or in advance.
since: 0.2.0
---

# rulelink recipe exec

Runs a [Recipe](../concepts/recipes.md): a sequence of Steps that guides you to a result, such as importing Rules. Some Steps are Questions, asked in the terminal unless you give the Answer in advance with `--answer`. Run it from the project root, after `rulelink init`.

## Example

```bash
rulelink recipe exec file-import --answer path=proposals.json
```

The Recipe says what it did when it ends. `file-import` prints one line per Rule it creates, then a total:

```text
Created RULE-004 (proposed): Discount is capped
Created RULE-005 (proposed): Credit note cancels an invoice
2 created, 2 skipped
```

Each proposal it skips is a warning on the error output, naming the Rule or proposal with the same statement:

```text
rulelink: warning: skipped proposal 2 (Invoice has a number): same statement as RULE-001
rulelink: warning: skipped proposal 4 (Discount is capped): same statement as proposal 1
```

Without `--answer`, the Recipe asks for the path in the terminal:

```bash
rulelink recipe exec file-import
```

## Arguments

| name   | description                   | example       |
| ------ | ----------------------------- | ------------- |
| `<id>` | The identifier of the Recipe. | `file-import` |

## Options

| name                    | description                                                                                                                                                                   | example                        |
| ----------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------ |
| `--answer <id>=<value>` | Answers the Question `<id>` in advance. Everything after the first `=` is the value. Repeat it to choose several options of one Question. Nothing is asked for that Question. | `--answer path=proposals.json` |

## Answers

- A text or yes/no Question takes one value; a yes/no Question takes `yes`, `no`, `y` or `n`. Any other `--answer` for it stops the run with the reason.
- Otherwise the Recipe, not Rulelink, decides whether an Answer is acceptable. When it refuses one typed in the terminal, it says why and asks again. When it refuses one given with `--answer`, the run stops with the reason.
- An `--answer` whose identifier no Question of the Recipe used is not an error: a warning names it and the identifiers the Recipe used, and the run goes on.
- To stop at a Question, press Ctrl-C or close the input (Ctrl-D). What the Recipe wrote in earlier Steps stays written.

## Exit codes

| code  | meaning                                                                                                                                  |
| ----- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `0`   | The Recipe ran to the end.                                                                                                               |
| `2`   | Unknown Recipe, malformed or refused `--answer`, input the Recipe refuses (such as an invalid proposals file), or invalid configuration. |
| `3`   | The rules file is missing, unreadable or invalid, cannot be written, or has no Identifier left.                                          |
| `4`   | An outside service the Recipe reads failed or refused the credentials.                                                                   |
| `10`  | Unexpected internal error.                                                                                                               |
| `130` | Stopped at a Question or by Ctrl-C.                                                                                                      |

## See also

- [Recipes](../concepts/recipes.md)
- [Proposals file](../concepts/proposals-file.md)
- [`rulelink rules approve`](rules-approve.md)
- [`rulelink rules reject`](rules-reject.md)
