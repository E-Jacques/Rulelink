---
title: Authentication
description: Learn how Rulelink authenticates to a Remote, and how to build a Remote that accepts each kind of credentials.
---

# Authentication

Every request to a Remote, except discovery, carries a token in an `Authorization: Bearer <token>` header. Rulelink finds that token in three places, in this order. The first one found is used.

| Order | Credentials                    | For                         |
| ----- | ------------------------------ | --------------------------- |
| 1     | `RULELINK_TOKEN`               | CI and other programs       |
| 2     | the session of `rulelink login` | people, through OpenID Connect |
| 3     | an SSH key                     | people who use SSH for Git  |

Add `--verbose` to any command to see which credentials it used. When none is found, or the Remote refuses the token, the command stops with exit code `4` and says how to authenticate.

## Technical token

`RULELINK_TOKEN` holds a token the Remote issued, sent as it is. Rulelink sends it only to the `url` of `[remote]` in `rulelink.toml`, and no environment variable can change that URL. Keep the token in the secret store of your CI.

For a server author: a technical token is any opaque string your Remote accepts. Rulelink never reads it.

## Session of `rulelink login`

`rulelink login` signs in with OpenID Connect, as the public client the Remote names in its [discovery document](contract.md#discovery). Rulelink reads `<issuer>/.well-known/openid-configuration`, then:

- by default, runs the authorization code flow with PKCE (`S256`). It opens the browser on the `authorization_endpoint` and receives the code on `http://127.0.0.1:<port>/callback`, a port chosen at random. Register this redirect URI, with any port, for the client.
- with `--device`, runs the device authorization flow. It shows the `verification_uri` and the `user_code`, then polls the `token_endpoint`.

Rulelink asks for the scopes `openid` and `offline_access`, and sends the `access_token` to the Remote. When the access token has expired and a `refresh_token` was given, Rulelink refreshes it without asking you.

The session is kept for one Remote and one Tenant:

- in the keychain of your operating system: the Keychain on macOS, the Credential Manager on Windows, the kernel keyring on Linux;
- in a file only you can read, in your user configuration folder (`rulelink/sessions/`), when there is no keychain.

To choose, set `RULELINK_SESSION_STORE` to `keychain` or `file`. Without it, Rulelink uses the keychain when it can. [`rulelink logout`](../cli/logout.md) forgets the session.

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
