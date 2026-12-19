---
title: Recipes
description: What a Recipe is, how its Questions are asked and answered, and the Recipes built into Rulelink.
---

# Recipes

A Recipe is a sequence of Steps that Rulelink runs to reach a result, such as importing Rules from another tool. It guides you through the choices that cannot be written in advance. You run one with [`rulelink recipe exec`](../cli/recipe-exec.md).

## Questions and Answers

Some Steps are Questions. Each has an identifier, unique within its Recipe, and is one of three kinds:

- **Text**: you type a value, such as a file path.
- **Choice**: you pick one option in a list, or several when the Recipe allows it. In the terminal, type the number of an option; separate several numbers with commas.
- **Yes/no**: you answer `yes` or `no` (`y` and `n` work too, in any case).

You can give an Answer in advance with `--answer <id>=<value>`; the Question is then not asked. A text or yes/no Question takes one value. For a choice, the value is the identifier of the option, and you repeat `--answer` to pick several. Answers are never read from `rulelink.toml`: the configuration describes the project, Answers describe one run.

Rulelink refuses an `--answer` that does not fit its Question, such as `maybe` for a yes/no Question. Otherwise the Recipe decides whether an Answer is acceptable. A refused Answer typed in the terminal is asked again; a refused `--answer` stops the run.

## What a Recipe writes

A Recipe writes as it runs: there is no preview. What it wrote before you stopped it stays written. The import Recipes built into Rulelink create only `proposed` Rules, never reuse an Identifier, and skip a candidate Rule whose statement is already known, so you review each new Rule with [`rulelink rules approve`](../cli/rules-approve.md) or [`rulelink rules reject`](../cli/rules-reject.md).

With a [Remote](../remote/README.md), a Recipe that imports Rules writes nothing itself: it sends the candidate Rules it finds to the Remote, which creates the `proposed` Rules and allocates their Identifiers. Each candidate the Remote skips as a duplicate is a warning naming the Rule it duplicates.

## Built-in Recipes

| identifier                                           | what it does                                                                                                    | Questions     |
| ---------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ------------- |
| [`file-import`](../reference/recipes/file-import.md) | Imports the proposals of a [proposals file](proposals-file.md), as `proposed` Rules, skipping known statements. | `path` (text) |

Each built-in Recipe has a page in the [Recipe reference](../reference/recipes/README.md).
