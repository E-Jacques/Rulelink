---
title: file-import
description: The Recipe that creates proposed Rules from a proposals file, skipping those whose statement is already known.
---

# file-import

Reads a [proposals file](../../concepts/proposals-file.md) and creates one `proposed` Rule for each proposal whose statement is new. Use it to bring an existing list of rules into the Source, or to add the Rules an AI agent proposes. Nothing it creates is `validated`: a person reviews each Rule afterwards with [`rulelink rules approve`](../../cli/rules-approve.md) or [`rulelink rules reject`](../../cli/rules-reject.md).

## Example

```bash
rulelink recipe exec file-import --answer path=proposals.json
```

Each Rule created gets one line, in the order of the file, then a total:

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

## Questions

| identifier | kind | what it asks                                                                 | example               |
| ---------- | ---- | ---------------------------------------------------------------------------- | --------------------- |
| `path`     | text | The path of the proposals file, relative to the project root. At most 2 MiB. | `path=proposals.json` |

A path typed in the terminal that cannot be imported is explained and asked again. Given with `--answer`, it stops the run.

## Settings

None.

## What it creates and skips

- Every Rule it creates is `proposed`, whatever the file says. A `status` or `id` in a proposal is ignored.
- Identifiers are allocated by Rulelink, as by [`rulelink rules add`](../../cli/rules-add.md). They are never taken from the file and never reused.
- A proposal is skipped when its statement is the statement of a Rule already in the Source, in any status, `rejected` included, or of an earlier proposal of the file. Statements are compared ignoring case, accents and extra spaces. Running the same import twice therefore creates nothing the second time.
- A proposal with no `origin` gets `{"kind": "import"}`.
- When nothing is created, the rules file is not written.

There is no preview: the Rules are created as the Recipe runs.

## When the file is refused

The file is the whole unit: if one proposal is invalid, nothing is created and the rules file is not changed. The error lists every invalid proposal by its number in the file (from 1) and says why, up to 50 of them, then counts the rest. For example:

```text
rulelink: invalid input: --answer path: proposals.json was not imported, nothing was changed:
  proposal 2: title is too long: 131 characters, at most 120 are allowed
  proposal 5: unknown field `evidence`, expected one of `title`, `statement`, `module`, `applications`, `scope`, `origin`, `id`, `status`
```

A file is refused when it is larger than 2 MiB, is not UTF-8 JSON, or does not follow the [proposals file format](../../concepts/proposals-file.md). The text of a proposal is data: Rulelink stores it and never acts on it.
