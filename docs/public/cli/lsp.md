---
title: rulelink lsp
description: Start the language server that an editor uses to open your project.
since: 0.3.0
---

# rulelink lsp

Starts the Rulelink language server, which talks to an editor over the standard input and output with the [Language Server Protocol](https://microsoft.github.io/language-server-protocol/). Your editor runs it for you: in a terminal, it only waits for messages.

In this version, the server opens the project and tells the editor when it cannot. It shows nothing about the Rules yet.

## Example

```bash
rulelink lsp
```

In Neovim 0.11 or later, this starts it for every project that has a `rulelink.toml`:

```lua
vim.lsp.config("rulelink", { cmd = { "rulelink", "lsp" }, root_markers = { "rulelink.toml" } })
vim.lsp.enable("rulelink")
```

## What the editor receives

- Each folder open in the editor is one project, if it directly contains a `rulelink.toml`. A folder without one is ignored.
- When a project cannot be opened, the editor shows an error with the folder and the reason, as [`rulelink doctor`](doctor.md) gives it, or [`rulelink check`](check.md) for a rules file that does not hold Rules in the expected shape. The other folders keep working. Fix the problem, then restart the server.
- With a [Remote](../remote/README.md), the server reads it once, when it opens the project, and warns when it uses the state kept on this machine instead. A Remote that you have not used from your machine yet, signed in to, or given a token for with `RULELINK_TOKEN` and `RULELINK_TOKEN_URL`, is not contacted, because opening a folder does not mean that you trust it: run [`rulelink login`](login.md) or `rulelink doctor` in the project, then restart the server.

The server stops when the editor asks for it, closes the standard input, or ends without a word. It then waits at most 2 seconds for projects still being opened and for its last messages to be read.

## Exit codes

| code | meaning                                                                        |
| ---- | ------------------------------------------------------------------------------ |
| `0`  | The editor left, whether or not it asked the server to stop.                   |
| `2`  | The command line is wrong: the command takes no argument.                      |
| `10` | Unexpected internal error, or a message that does not follow the protocol.     |

## See also

- [`rulelink doctor`](doctor.md)
- [`rulelink check`](check.md)
- [Configuration](../concepts/configuration.md)
