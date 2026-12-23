---
title: rulelink login
description: Sign in to the Remote of the project with the identity provider of your organisation.
since: 0.3.0
---

# rulelink login

Signs you in to the Remote that `rulelink.toml` names, with the identity provider the Remote uses, and keeps the session on your machine for that Remote and Tenant. Run it once from the project root before the first command that reads the Remote. By default it opens your browser; on a machine without one, such as an SSH session or a container, use `--device`. You do not need it in CI, where the identity of the job or `RULELINK_TOKEN` is used, nor if the Remote accepts your SSH key. See [Authentication](../remote/authentication.md).

## Example

```bash
rulelink login
```

Rulelink opens the sign-in page, prints its URL in case the browser does not open, and waits until you have signed in:

```text
Opening https://id.acme.io/authorize?... in your browser. If it does not open, open the URL yourself.
Signed in to https://rules.acme.io for the Tenant acme.
```

On a machine with no browser:

```bash
rulelink login --device
```

```text
Open https://id.acme.io/device on any device and enter the code WDJB-MJHT.
Signed in to https://rules.acme.io for the Tenant acme.
```

## Options

| name       | description                                                                                 | example    |
| ---------- | ------------------------------------------------------------------------------------------- | ---------- |
| `--device` | Signs in with a URL and a code to enter on another device, instead of opening a browser here. | `--device` |

## Exit codes

| code  | meaning                                                                                                                   |
| ----- | ------------------------------------------------------------------------------------------------------------------------- |
| `0`   | You are signed in; the session is kept.                                                                                   |
| `2`   | `rulelink.toml` is missing, invalid or has no `[remote]` section.                                                         |
| `4`   | The Remote or the identity provider cannot be reached, offers no sign-in with OpenID Connect, or refused or ended the sign-in. |
| `10`  | Unexpected internal error, such as a session that cannot be kept.                                                         |
| `130` | You stopped the command (Ctrl-C) before signing in.                                                                      |

## See also

- [`rulelink logout`](logout.md)
- [Set up a Remote](../remote/README.md)
- [Authentication](../remote/authentication.md)
