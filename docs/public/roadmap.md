---
title: Roadmap
description: See what each Rulelink Product offers now, what comes next and what comes later.
---

# Roadmap

This page lists what each Product offers now, what comes next and what comes later. It has no dates. Items under Next and Later are announced: they do not exist yet, and their order and content can change.

Everything else in this documentation describes only what the current version does.

## CLI

The command line, `rulelink`.

### Now

- Set up a project with [`rulelink init`](cli/init.md).
- Create, review, search and retire Rules with the [`rulelink rules`](cli/README.md) commands.
- Keep the Source in its canonical form with [`rulelink rules format`](cli/rules-format.md).
- Create proposed Rules from a [proposals file](concepts/proposals-file.md) with the [`file-import`](reference/recipes/file-import.md) Recipe, run by [`rulelink recipe exec`](cli/recipe-exec.md).
- Create proposed Rules from the Rules written in Jira issues, on Jira Cloud or Jira Data Center. Pick the issues with a JQL query, with the [`jira-import`](reference/recipes/jira-import.md) Recipe, or choose them in a sprint, with the [`jira-ticket-import`](reference/recipes/jira-ticket-import.md) Recipe.
- List the code that cites a Rule with [`rulelink where`](cli/where.md), or show the Rule with that code with [`rulelink explain`](cli/explain.md).
- List the Rules that some files or directories cite, for you or your AI agent, with [`rulelink context`](cli/context.md).
- Let your AI agent read Rules, annotate code and propose Rules, with a person approving each one, with the [Rulelink Skills](guides/use-rulelink-with-an-ai-agent.md).
- Report Findings for the whole project with [`rulelink check`](cli/check.md): an unknown Rule in code, an obsolete Rule still cited, a validated Rule with no code, two Rules with the same Identifier, a malformed rules file.

- Share one set of Rules, their numbering and the check policy between several repositories through a [Remote](remote/README.md): a server built from the contract Rulelink publishes. Sign in with [`rulelink login`](cli/login.md), an SSH key or a token in CI; every `check` sends its report to the Remote.

### Next (announced)

- Install with a package manager.

### Later (announced)

- Import Rules from more tools, such as CSV files and GitHub issues.
- Publish Rules as a readable page, for example in Confluence.
- Install from more places.
- More ways to read Findings, such as in CI tools.

## IDE Support

### Now

Nothing yet.

### Next (announced)

- An extension for VS Code that shows the Rule behind an Annotation.

### Later (announced)

- An extension for IntelliJ.

## Rulelink Cloud

Rulelink Cloud is coming soon.
