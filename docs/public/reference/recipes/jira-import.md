---
title: jira-import
description: The Recipe that creates proposed Rules from the Jira issues a JQL query returns, finding the Rules written in their descriptions.
---

# jira-import

Reads every Jira issue a JQL query returns, finds the Rules written in each description, and creates one `proposed` Rule for each Rule whose statement is new. It works with Jira Cloud and Jira Data Center. It only reads Jira: nothing is written back.

## Example

In `rulelink.toml`:

```toml
[recipe.jira-import]
url = "https://acme.atlassian.net"
```

In an issue description:

```text
RULE FACT_1 : An invoice is numbered without gaps
RULE FACT_2 : A discount is capped at 30%
```

Then:

```bash
export RULELINK_JIRA_EMAIL=you@acme.example
export RULELINK_JIRA_TOKEN=<your API token>
rulelink recipe exec jira-import --answer jql="project = FAC AND labels = business-rule"
```

Each Rule created gets one line, then a total:

```text
Created RULE-004 (proposed): An invoice is numbered without gaps
Created RULE-005 (proposed): A discount is capped at 30%
2 created, 1 skipped
```

Each proposal it skips is a warning on the error output, naming the Rule or proposal with the same statement:

```text
rulelink: warning: skipped FAC-12 (Every invoice has a number): same statement as RULE-001
```

## Questions

| identifier | kind | what it asks                           | example             |
| ---------- | ---- | -------------------------------------- | ------------------- |
| `jql`      | text | The JQL query that selects the issues. | `jql=project = FAC` |

`--answer jql=…` keeps everything after the first `=`, so the query may hold `=` signs. A query Jira refuses is explained with Jira's message; typed in the terminal, it is asked again.

## Settings

The `[recipe.jira-import]` section of `rulelink.toml`. An unknown key, or a wrong value, stops the run before anything is asked, with every problem listed.

| Key       | Type | Required | Default                                                                           |
| --------- | ---- | -------- | --------------------------------------------------------------------------------- |
| `url`     | text | yes      | none                                                                              |
| `edition` | text | no       | `"auto"`                                                                          |
| `pattern` | text | no       | `(?m)^[ \t]*RULE[ \t]+(?P<code>[A-Za-z0-9_-]+)[ \t]*:[ \t]*(?P<title>.+?)[ \t]*$` |

### url

The address of the Jira site, starting with `https://` or `http://`, such as `https://acme.atlassian.net` or `https://jira.acme.example/jira`. It holds no query (`?`) or fragment (`#`).

### edition

`"cloud"`, `"data-center"` (also for Jira Server) or `"auto"`. With `"auto"`, Rulelink asks the site which edition it runs. Set it when the site refuses that question to anonymous requests.

### pattern

The regular expression that finds the Rules in the text of a description. Each match is one candidate Rule, so an issue may hold several. Its named groups give the values:

- `title`, required: the title of the Rule.
- `statement`: its statement. Without it, the statement is the title.
- `module`: its module.

Other groups, such as `code`, are allowed and not used: Rulelink allocates the Identifiers. The description is read as plain text, one line per paragraph, list item or heading, so `^` and `$` with `(?m)` match a line. The syntax is that of the Rust [`regex`](https://docs.rs/regex/latest/regex/#syntax) crate.

```toml
[recipe.jira-import]
url = "https://jira.acme.example"
edition = "data-center"
pattern = '(?m)^BR\s*:\s*(?P<title>[^|]+?)\s*\|\s*(?P<statement>.+)$'
```

## Credentials

Credentials come only from environment variables, never from `rulelink.toml`:

| Edition     | Variables                                                                              |
| ----------- | -------------------------------------------------------------------------------------- |
| Cloud       | `RULELINK_JIRA_EMAIL` (your Atlassian e-mail) and `RULELINK_JIRA_TOKEN` (an API token) |
| Data Center | `RULELINK_JIRA_TOKEN` (a personal access token)                                        |

Rulelink checks them before asking anything. A missing variable, or credentials Jira refuses, stops the run with a message naming the variable, and the exit code `4`.

## What it creates and skips

- Every Rule it creates is `proposed`. Its origin is the issue: `{"kind": "jira", "ref": "FAC-12", "url": "https://acme.atlassian.net/browse/FAC-12"}`.
- Identifiers are allocated by Rulelink, as by [`rulelink rules add`](../../cli/rules-add.md).
- A candidate is skipped when its statement is that of a Rule already in the Source, in any status, or of an earlier candidate. Statements are compared ignoring case, accents and extra spaces. Running the same import twice creates nothing the second time.
- A candidate that is not a valid Rule, such as a title longer than 120 characters, is reported as not imported, with the reason; the others are imported.
- When nothing is created, the rules file is not written.

## Related

- [Recipes](../../concepts/recipes.md)
- [`rulelink recipe exec`](../../cli/recipe-exec.md)
- [Recipe settings](../configuration/recipe.md)
