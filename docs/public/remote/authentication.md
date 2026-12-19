---
title: Authentication
description: Learn how Rulelink authenticates to a Remote, and how to build a Remote that accepts each kind of credentials.
---

# Authentication

Every request to a Remote, except discovery, carries a token in an `Authorization: Bearer <token>` header. Rulelink finds that token in three places, in this order. The first one found is used.

| Order | Credentials                    | For                         |
| ----- | ------------------------------ | --------------------------- |
| 1     | `RULELINK_TOKEN` with `RULELINK_TOKEN_URL` | CI and other programs |
| 2     | the session of `rulelink login` | people, through OpenID Connect |
| 3     | an SSH key                     | people who use SSH for Git  |

Add `--verbose` to any command to see which credentials it used. When none is found, or the Remote refuses the token, the command stops with exit code `4` and says how to authenticate.

## Technical token

`RULELINK_TOKEN` holds a token the Remote issued, sent as it is. Set `RULELINK_TOKEN_URL` to the URL of the Remote that issued it, as `[remote] url` writes it:

```bash
RULELINK_TOKEN_URL=https://rules.acme.io RULELINK_TOKEN="$REMOTE_TOKEN" rulelink check
```

Rulelink sends the token only when `RULELINK_TOKEN_URL` names the `url` of `[remote]` in `rulelink.toml`. A repository, or a pull request, that points `[remote]` at another host therefore never receives it. When `RULELINK_TOKEN` is set and `RULELINK_TOKEN_URL` is missing or names another Remote, the command stops with exit code `2` and sends nothing; no other credentials are tried. Keep the token in the secret store of your CI.

For a server author: a technical token is any opaque string your Remote accepts. Rulelink never reads it.

## Session of `rulelink login`

`rulelink login` signs in with OpenID Connect, as the public client the Remote names in its [discovery document](contract.md#discovery). Rulelink reads `<issuer>/.well-known/openid-configuration`, then:

- by default, runs the authorization code flow with PKCE (`S256`). It opens the browser on the `authorization_endpoint` and receives the code on `http://127.0.0.1:<port>/callback`, a port chosen at random. Register this redirect URI, with any port, for the client.
- with `--device`, runs the device authorization flow. It shows the `verification_uri` and the `user_code`, then polls the `token_endpoint`.

Rulelink asks for the scopes `openid` and `offline_access`, and sends the `access_token` to the Remote. When the access token has expired and a `refresh_token` was given, Rulelink refreshes it without asking you. When the identity provider cannot be reached to refresh it, and no SSH key serves, commands that read use the [last state read](README.md), as when the Remote itself cannot be reached. When it refuses, the error says that the session has expired: run `rulelink login` again.

The session is kept for one Remote and one Tenant:

- on macOS and Windows, in the keychain of your operating system: the Keychain, or the Credential Manager;
- on Linux, and where the keychain cannot be used, in a file only you can read, in your user configuration folder (`rulelink/sessions/`).

To choose, set `RULELINK_SESSION_STORE` to `keychain` or `file`. On Linux, `keychain` is the kernel keyring: it forgets the session when the machine restarts, so you sign in again. [`rulelink logout`](../cli/logout.md) forgets the session.

## SSH key

When the discovery document gives an SSH address, Rulelink runs:

```bash
ssh -o BatchMode=yes git@rules.acme.io rulelink-authenticate acme/payments
```

with the key your SSH agent or configuration already uses. `BatchMode` makes sure SSH never asks you anything. The Remote answers on the standard output with a short-lived token, which Rulelink uses over HTTPS for this command only:

```json
{"token": "eyJhbGciOi..."}
```

For a server author: accept the command `rulelink-authenticate <tenant>/<project>` for the keys you know, refuse it with a non-zero exit status otherwise, and issue a token valid for a few minutes. If the command fails, Rulelink goes on as if it had no credentials.

## Related

- [Set up a Remote](README.md)
- [Remote contract](contract.md)
- [`rulelink login`](../cli/login.md)
- [`rulelink logout`](../cli/logout.md)
