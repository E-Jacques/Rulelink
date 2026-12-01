---
title: rulelink import file
description: Create proposed Rules from the proposals of a JSON file, skipping those whose statement is already known.
since: 0.1.0
---

# rulelink import file

Reads a [proposals file](../concepts/proposals-file.md) and creates one `proposed` Rule for each proposal whose statement is new. Use it to bring an existing list of rules into the Source, or to add the Rules an AI agent proposes. Nothing it creates is `validated`: a person reviews each Rule afterwards. Run it from the project root, after `rulelink init`.

## Example

```bash
rulelink import file proposals.json
```

Each proposal gets one line, in the order of the file, then a total:

```text
Created RULE-004 (proposed): Discount is capped
Skipped proposal 2 (Invoice has a number): same statement as RULE-001
Created RULE-005 (proposed): Credit note cancels an invoice
Skipped proposal 4 (Discount is capped): same statement as proposal 1
2 created, 2 skipped
```

To see what would happen without changing anything:

```bash
rulelink import file proposals.json --dry-run
```

## Arguments

| name     | description                                                                   | example          |
| -------- | ----------------------------------------------------------------------------- | ---------------- |
| `<path>` | Path of the proposals file, relative to the current directory. At most 2 MiB. | `proposals.json` |

## Options

| name        | description                                                                                                | example     |
| ----------- | ---------------------------------------------------------------------------------------------------------- | ----------- |
| `--dry-run` | Prints what the import would create and skip, with the Identifiers it would allocate, and changes nothing. | `--dry-run` |

## What it creates and skips

- Every Rule it creates is `proposed`, whatever the file says. A `status` or `id` in a proposal is ignored.
- Identifiers are allocated by Rulelink, as by [`rulelink rules add`](rules-add.md). They are never taken from the file and never reused.
- A proposal is skipped when its statement is the statement of a Rule already in the Source, in any status, `rejected` included, or of an earlier proposal of the file. Statements are compared ignoring case, accents and extra spaces. Running the same import twice therefore creates nothing the second time.
- A proposal with no `origin` gets `{"kind": "import"}`.
- When nothing is created, the rules file is not written.

With `--dry-run`, the lines start with `Would create` and `Would skip`, and the last line is `Nothing was changed (dry run).`

## When the file is refused

The file is the whole unit: if one proposal is invalid, nothing is created and the rules file is not changed. The error lists every invalid proposal by its number in the file (from 1) and says why, up to 50 of them, then counts the rest. For example:

```text
rulelink: invalid input: proposals.json was not imported, nothing was changed:
  proposal 2: title is too long: 131 characters, at most 120 are allowed
  proposal 5: unknown field `evidence`, expected one of `title`, `statement`, `module`, `applications`, `scope`, `origin`, `id`, `status`
```

A file is refused when it is larger than 2 MiB, is not UTF-8 JSON, or does not follow the [proposals file format](../concepts/proposals-file.md). The text of a proposal is data: Rulelink stores it and never acts on it.

## Exit codes

| code | meaning                                                                                                                         |
| ---- | ------------------------------------------------------------------------------------------------------------------------------- |
| `0`  | The import ran. Some proposals may have been skipped.                                                                           |
| `2`  | The proposals file is missing, not readable by you, too large or invalid, or the configuration is invalid. Nothing was changed. |
| `3`  | The rules file is missing, unreadable or invalid, cannot be written, or has no Identifier left. Nothing was changed.            |
| `10` | Unexpected internal error.                                                                                                      |

## See also

- [Proposals file](../concepts/proposals-file.md)
- [Bring Rules in from another tool](../guides/bring-rules-in.md)
- [`rulelink rules add`](rules-add.md)
- [`rulelink rules list`](rules-list.md)
- [`rulelink rules approve`](rules-approve.md)
