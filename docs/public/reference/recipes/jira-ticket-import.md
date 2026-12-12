---
title: jira-ticket-import
description: The Recipe that creates proposed Rules from Jira issues chosen in a sprint of a board, finding the Rules written in their descriptions.
---

# jira-ticket-import

Asks which sprint of a Jira board, then which of its issues, and creates one `proposed` Rule for each Rule written in the chosen issues whose statement is new. Use it to bring in the Rules of the tickets you are working on, without writing a JQL query. It works with Jira Cloud and Jira Data Center, and only reads Jira.

## Example

In `rulelink.toml`:

```toml
[recipe.jira-ticket-import]
url = "https://acme.atlassian.net"
board = 12
```

In the terminal:

```bash
export RULELINK_JIRA_EMAIL=you@acme.example
export RULELINK_JIRA_TOKEN=<your API token>
rulelink recipe exec jira-ticket-import
```

```text
sprint: Sprint of board 12
  1. Sprint 41 (active)
  2. Sprint 42 (future)
  3. Sprint 40 (closed)
Type the number of an option.
> 1
issue: Issues of Sprint 41 to read
  1. FAC-1402: Number the invoices
  2. FAC-1410: Cap the discounts
Type the numbers of one or more options, separated by commas.
> 1,2
Created RULE-004 (proposed): An invoice is numbered without gaps
Created RULE-005 (proposed): A discount is capped at 30%
2 created, 0 skipped
```

The same run, with every Answer given in advance:

```bash
rulelink recipe exec jira-ticket-import --answer sprint=41 --answer issue=FAC-1402 --answer issue=FAC-1410
```

## Questions

| identifier | kind                | what it asks                                                                                                                                     | example          |
| ---------- | ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------- |
| `sprint`   | choice, one         | The sprint, among those of the board: active first, then future, then closed (most recent first). Its identifier is the sprint's number in Jira. | `sprint=41`      |
| `issue`    | choice, one or more | The issues, among those of the chosen sprint, by key. Repeat `--answer issue=…` for several.                                                     | `issue=FAC-1402` |

In the terminal you choose by number, among the options listed. Given with `--answer`, a sprint of another board or an issue that is not in the chosen sprint stops the run with the reason (exit code `2`). An issue given twice is read once. A sprint with no issue is refused: in the terminal, choose another one. The sprints and the issues are read from Jira once per run.

A `board` Jira does not know, or a board without sprints (a Kanban board), stops the run with Jira's message and the exit code `2`: fix `board` in `rulelink.toml`.

## Settings

The `[recipe.jira-ticket-import]` section of `rulelink.toml`. An unknown key, or a wrong value, stops the run before anything is asked, with every problem listed.

| Key       | Type    | Required | Default                                                                           |
| --------- | ------- | -------- | --------------------------------------------------------------------------------- |
| `url`     | text    | yes      | none                                                                              |
| `board`   | integer | yes      | none                                                                              |
| `edition` | text    | no       | `"auto"`                                                                          |
| `pattern` | text    | no       | `(?m)^[ \t]*RULE[ \t]+(?P<code>[A-Za-z0-9_-]+)[ \t]*:[ \t]*(?P<title>.+?)[ \t]*$` |

`board` is the number of a Scrum board, as in its address (`…/boards/12`). `url`, `edition` and `pattern` are those of [`jira-import`](jira-import.md#settings).

## Credentials

The same as [`jira-import`](jira-import.md#credentials): `RULELINK_JIRA_EMAIL` and `RULELINK_JIRA_TOKEN` on Cloud, `RULELINK_JIRA_TOKEN` on Data Center. They are checked before anything is asked.

## What it creates and skips

As [`jira-import`](jira-import.md#what-it-creates-and-skips): every Rule is `proposed`, its origin is the issue, known statements are skipped, and nothing is written to Jira.

## Related

- [Recipes](../../concepts/recipes.md)
- [`rulelink recipe exec`](../../cli/recipe-exec.md)
- [Recipe settings](../configuration/recipe.md)
