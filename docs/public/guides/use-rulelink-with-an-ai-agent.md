---
title: Use Rulelink with an AI agent
description: Learn how to install the two Rulelink Skills so your AI agent reads your Rules and helps you build them.
---

# Use Rulelink with an AI agent

Rulelink has two Skills: folders of instructions that your AI agent loads. `rulelink-consult` lets your agent read the Rules that apply to the code it works on. `rulelink-bootstrap` builds the Rules of an existing codebase with you, and links the code to them. A person still approves every Rule: the Skills tell the agent never to do it.

## Before you start

- The `rulelink` command is installed. See [Installation](../installation.md).
- Your project has a Source, created by [`rulelink init`](../cli/init.md).
- Your AI agent reads Skills in the Agent Skills format, as Claude Code, Codex, Copilot, Cursor and Gemini CLI do.

## Install the Skills

Run one of these commands at the root of your project. Each one copies the Skills into the folder your agent reads. Rulelink installs nothing itself.

With `npx skills`:

```bash
npx skills add E-Jacques/rulelink --skill rulelink-consult
npx skills add E-Jacques/rulelink --skill rulelink-bootstrap
```

Name each Skill as shown. The Rulelink repository also holds instructions for the people who build Rulelink, which you do not want in your project.

With APM, one Skill at a time:

```bash
apm install E-Jacques/rulelink/skills/rulelink-consult
apm install E-Jacques/rulelink/skills/rulelink-bootstrap
```

Without either tool, copy the folders `skills/rulelink-consult` and `skills/rulelink-bootstrap` of the [Rulelink repository](https://github.com/E-Jacques/rulelink) into the Skills folder of your agent, for example `.claude/skills/` for Claude Code or `.agents/skills/` for Codex.

Commit the installed Skills, so everyone on the team, and every agent, uses the same ones.

## Read the Rules with `rulelink-consult`

Your agent loads `rulelink-consult` when it works on code in a project that has a `rulelink.toml`. The Skill only reads: it changes neither your code nor your Rules. With it, the agent:

- lists the Rules that the code it works on cites, with [`rulelink context`](../cli/context.md);
- finds other Rules about the same topic, with [`rulelink rules search`](../cli/rules-search.md), and reads them with [`rulelink explain`](../cli/explain.md);
- sees where a Rule is implemented, with [`rulelink where`](../cli/where.md), and what is broken, with [`rulelink check`](../cli/check.md).

You do not need to name the Skill. Ask as usual:

```text
Cap the discount of B2B orders in src/billing/discount.rs.
```

The agent reads the Rules about discounts first, and keeps the `validated` ones true.

## Build the Rules of an existing codebase with `rulelink-bootstrap`

Use `rulelink-bootstrap` once on code that has no Rules yet, a module at a time. Your agent never starts it on its own: you start it. In Claude Code, type:

```text
/rulelink-bootstrap src/billing
```

The agent then:

1. Lists the Rules you already have, so it does not propose them again.
2. Reads the code and writes one Rule per functional requirement it finds into `rulelink-proposals.json`, a [proposals file](../concepts/proposals-file.md) at the root of your project.
3. Shows you the file and waits. Correct it, or ask the agent to.
4. Runs the [`file-import`](../reference/recipes/file-import.md) Recipe with [`rulelink recipe exec`](../cli/recipe-exec.md). Every Rule it creates is `proposed`: you review each one. It then deletes the file.
5. Gives you the commands to approve or reject each Rule, and waits.

Approve the Rules you agree with yourself:

```bash
rulelink rules approve RULE-004
```

Then tell the agent you are done. It writes an Annotation, `@rule RULE-004`, in the documentation comment of each function that implements an approved Rule, or above the line that applies it, and runs `rulelink check`.

## Do and do not

| Do                                                            | Do not                                             |
| ------------------------------------------------------------- | -------------------------------------------------- |
| Approve or reject each proposed Rule yourself.                | Let the agent run `rulelink rules approve`.        |
| Read the proposals file before the import.                    | Import a proposals file nobody read.               |
| Run `rulelink check` in CI, so a missing Annotation is found. | Rely on the agent alone to keep Annotations right. |

## Next steps

- [Specify Rules in code](../concepts/specify-rules-in-code.md)
- [Bring Rules in from another tool](bring-rules-in.md)
- [Manage a Rule's lifecycle](manage-a-rule-lifecycle.md)
- [Run Rulelink in CI](run-rulelink-in-ci.md)
- [`rulelink context`](../cli/context.md)
