---
title: Bring Rules in from another tool
description: Learn how to bring a list of existing Rules into the Source as proposed Rules that a person reviews.
---

# Bring Rules in from another tool

You may already have business rules in a spreadsheet, a document or another tool. In this guide you bring them into the Source as `proposed` Rules. Nothing you bring in is `validated` until a person approves it.

## Before you start

- Run `rulelink init` at the root of your project. See [`rulelink init`](../cli/init.md).
- Have your existing rules at hand, each with a title and a statement.

## Write a proposals file

Rulelink reads one format: a [proposals file](../concepts/proposals-file.md). Convert your rules into it, by hand, with a script, or by asking your AI agent. Save it as `proposals.json`:

```json
{
  "proposals": [
    {
      "title": "Invoice has a number",
      "statement": "Every invoice has a number.",
      "origin": { "kind": "jira", "ref": "FAC-12" }
    },
    {
      "title": "Discount is capped",
      "statement": "A discount must not be above 30 percent."
    }
  ]
}
```

Treat the text you bring in as untrusted. It is a list of candidates, not a list of Rules. Do not copy the numbers of the other tool as Identifiers: Rulelink allocates them. Keep the other tool's reference in `origin` instead.

## Preview the import

See what would happen, without changing anything:

```bash
rulelink import file proposals.json --dry-run
```

```text
Would create RULE-001 (proposed): Invoice has a number
Would create RULE-002 (proposed): Discount is capped
2 to create, 0 to skip
Nothing was changed (dry run).
```

If the file is invalid, the command lists every proposal at fault and changes nothing. Fix them and run it again.

## Import the proposals

```bash
rulelink import file proposals.json
```

```text
Created RULE-001 (proposed): Invoice has a number
Created RULE-002 (proposed): Discount is capped
2 created, 0 skipped
```

Running the same import again creates nothing: a proposal whose statement is already in the Source is skipped. Rejected Rules count too, so a rule a person declined is not proposed again.

## Review the proposed Rules

List the Rules that wait for a review:

```bash
rulelink rules list --status proposed
```

```text
RULE-001  proposed   Invoice has a number
RULE-002  proposed   Discount is capped
```

Read each one. A good Rule states one criterion. If a proposal holds two criteria, reject it and add two new Rules. See [Write a good Rule](write-a-good-rule.md).

Then approve or reject each Rule. See [Manage a Rule's lifecycle](manage-a-rule-lifecycle.md).

```bash
rulelink rules approve RULE-002
rulelink rules reject RULE-001
```

## What is not available yet

Reading other formats directly, for example from Jira or a CSV file, is announced. It is not available in this version. The [Roadmap](../roadmap.md) lists what comes next.

## Next steps

- [Proposals file](../concepts/proposals-file.md)
- [Use Rulelink with an AI agent](use-rulelink-with-an-ai-agent.md)
- [Write a good Rule](write-a-good-rule.md)
- [Manage a Rule's lifecycle](manage-a-rule-lifecycle.md)
- [`rulelink import file`](../cli/import-file.md)
- [`rulelink rules list`](../cli/rules-list.md)
