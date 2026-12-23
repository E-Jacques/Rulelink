---
title: Set up a Remote
description: Learn how to make several repositories share one set of Rules and one check policy through a Remote.
---

# Set up a Remote

A Remote is a server that holds, for one project of a Tenant, its Rules, the levels of its Findings and the results of each `check`. Your repositories name it in `rulelink.toml`, and every command reads from it and writes through it. The checks still run on your machine.

Rulelink does not provide a Remote. Your organisation runs one that follows the [Remote contract](contract.md).

## Before you start

You need:

- the URL of your Remote, such as `https://rules.acme.io`;
- the name of your Tenant, such as `acme`, and of your project, such as `payments`;
- an account with the identity provider of your organisation, an SSH key the Remote knows, a CI job whose identity the Remote accepts, or a technical token.

## Name the Remote

Add a `[remote]` section to `rulelink.toml`:

```toml
version = 1

[remote]
url = "https://rules.acme.io"
tenant = "acme"
project = "payments"

[scan]
exclude = ["vendor/"]
```

With a Remote, the Rules, their prefix and the levels of the Findings live on the Remote. Remove `[source]`, `rules.prefix` and `[check.levels]`: Rulelink refuses them next to `[remote]`, so that no repository applies its own policy. `[scan]` and `[recipe.<id>]` stay in `rulelink.toml`: they describe your repository.

Rulelink finds everything else about the Remote, such as how to sign in, from its URL. See the [configuration reference](../reference/configuration/remote.md).

## Sign in

Sign in once on your machine:

```bash
rulelink login
```

Rulelink opens your browser on the sign-in page of your organisation. On a machine with no browser, such as an SSH session or a container, add `--device`: Rulelink shows a URL and a code to enter on another device. See [`rulelink login`](../cli/login.md).

If the Remote knows your SSH key, you do not need to sign in: Rulelink asks the Remote for a token over SSH, with the key you already use for Git.

To sign out, for example on a shared machine, run [`rulelink logout`](../cli/logout.md).

## Authenticate in CI

A pipeline has no person to sign in. If your Remote accepts the identity of a CI job, the job needs no stored token: see [Run Rulelink in CI](../guides/run-rulelink-in-ci.md#use-a-remote).

Otherwise, ask the administrator of the Remote for a technical token. Give it to the job in the `RULELINK_TOKEN` environment variable, and the URL of the Remote it is for in `RULELINK_TOKEN_URL`:

```bash
RULELINK_TOKEN_URL=https://rules.acme.io RULELINK_TOKEN="$REMOTE_TOKEN" rulelink check
```

`RULELINK_TOKEN` wins over all other credentials. It is sent only when `RULELINK_TOKEN_URL` names the Remote of `rulelink.toml`, so a branch that changes `[remote]` cannot draw it elsewhere. See [Authentication](authentication.md).

To see which credentials a command used, add `--verbose`:

```bash
rulelink check --verbose
```

## What changes for each command

- `check`, `explain`, `where`, `context`, `rules list` and `rules search` use the Rules and levels on the Remote now.
- `rules add`, `rules edit`, `rules approve`, `rules reject` and `rules obsolete` write through the Remote. The Remote allocates the Identifier of a new Rule.
- A Recipe sends the candidate Rules it finds to the Remote, which creates the `proposed` Rules. Each candidate the Remote skips as a duplicate is shown as a warning.
- Every `check` sends its report to the Remote, with the SHA of the last commit and whether a scanned file is not committed. If the send fails, `check` warns and keeps its exit code.
- `rules format` works on a rules file only, so it stops with a configuration error.

## Work offline

Each command keeps the last state it read in your user cache folder, never in the repository. When the Remote cannot be reached, the command uses that state and warns with the date it was read:

```text
rulelink: warning: the Remote https://rules.acme.io cannot be reached (connection refused); using the Rules and levels read on 2026-12-16T09:12:04Z
```

Writes need the Remote. On a machine that has never read the state, a command stops with exit code `4` and asks you to connect once.

## When the Remote and Rulelink disagree

- If the Remote does not do what a command is for, such as approving a Rule, the command stops with exit code `4` and says what to do instead.
- If the Remote sends a setting this version cannot understand, such as an unknown level, every command stops with exit code `4`. Update Rulelink, or ask the administrator of the Remote.
- A Finding name this version does not know is ignored with a warning.

## Next steps

- [Authentication](authentication.md)
- [Remote contract](contract.md)
- [Remote configuration reference](../reference/configuration/remote.md)
- [Run Rulelink in CI](../guides/run-rulelink-in-ci.md)
