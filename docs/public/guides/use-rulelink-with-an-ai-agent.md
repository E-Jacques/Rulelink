---
title: Use Rulelink with an AI agent
description: Learn how to install the two Rulelink skills so your AI agent reads, cites and proposes Rules.
---

# Use Rulelink with an AI agent

Rulelink has two Skills: folders of instructions that your AI agent loads. With them, your agent reads the Rules before it changes code, writes the Annotations, and proposes Rules for code that has none. A person still approves every Rule: the Skills tell the agent never to do it.

## Before you start

- The `rulelink` command is installed. See [Installation](../installation.md).
- Your project has a Source, created by [`rulelink init`](../cli/init.md).
- Your AI agent reads Skills in the Agent Skills format, as Claude Code, Codex, Copilot, Cursor and Gemini CLI do.

## Install the Skills

Run one of these commands at the root of your project. Each one copies the Skills into the folder your agent reads. Rulelink installs nothing itself.

With `npx skills`:

```bash
npx skills add E-Jacques/rulelink --skill rulelink-consult
npx skills add E-Jacques/rulelink --skill rulelink-retrodoc
```

Name each Skill as shown. The Rulelink repository also holds instructions for the people who build Rulelink, which you do not want in your project.

With APM, one Skill at a time:

```bash
apm install E-Jacques/rulelink/skills/rulelink-consult
apm install E-Jacques/rulelink/skills/rulelink-retrodoc
```

Without either tool, copy the folders `skills/rulelink-consult` and `skills/rulelink-retrodoc` of the [Rulelink repository](https://github.com/E-Jacques/rulelink) into the Skills folder of your agent, for example `.claude/skills/` for Claude Code or `.agents/skills/` for Codex.

Commit the installed Skills, so everyone on the team, and every agent, uses the same ones.

## Change code with `rulelink-consult`

Your agent loads `rulelink-consult` when it changes code in a project that has a `rulelink.toml`. It then:

1. Lists the Rules that the files it will change already cite, with [`rulelink context`](../cli/context.md).
2. Searches for other Rules about the same topic, with [`rulelink rules search`](../cli/rules-search.md), and reads them with [`rulelink explain`](../cli/explain.md).
3. Respects the `validated` Rules while it writes the code.
4. Writes an Annotation above the code that implements or tests each Rule, and checks with [`rulelink where`](../cli/where.md) that Rulelink sees it.
5. Runs [`rulelink check`](../cli/check.md) and fixes every error.

You do not need to name the Skill. Ask for the change as usual:

```text
Cap the discount of B2B orders in src/billing/discount.rs.
```

At the end, the agent lists the Rules it applied and the warnings that remain.

## Propose Rules with `rulelink-retrodoc`

Use `rulelink-retrodoc` on code that has no Rules yet. Ask your agent, for example:

```text
Document the business rules of src/billing.
```

The agent then:

1. Lists the Rules you already have, so it does not propose them again.
2. Reads the code and writes the Rules it finds into `rulelink-proposals.json`, a [proposals file](../concepts/proposals-file.md) at the root of your project.
3. Shows you the file and waits. Correct it, or ask the agent to.
4. Runs [`rulelink import file`](../cli/import-file.md), first with `--dry-run`, then for real. Every Rule it creates is `proposed`. It then deletes the file.
5. Gives you the commands to approve or reject each Rule, and waits.

Approve the Rules you agree with yourself:

```bash
rulelink rules approve RULE-004
```

Then tell the agent you are done. It writes the Annotations for the approved Rules and runs `rulelink check`.

## Do and do not

| Do                                                            | Do not                                                    |
| ------------------------------------------------------------- | --------------------------------------------------------- |
| Approve or reject each proposed Rule yourself.                | Let the agent run `rulelink rules approve`.               |
| Read the proposals file before the import.                    | Import a proposals file nobody read.                      |
| Run `rulelink check` in CI, so a missing Annotation is found. | Rely on the agent alone to keep Annotations right.        |

## Next steps

- [Specify Rules in code](../concepts/specify-rules-in-code.md)
- [Bring Rules in from another tool](bring-rules-in.md)
- [Manage a Rule's lifecycle](manage-a-rule-lifecycle.md)
- [Run Rulelink in CI](run-rulelink-in-ci.md)
- [`rulelink context`](../cli/context.md)
