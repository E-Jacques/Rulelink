---
title: Authentication
description: Learn how Rulelink authenticates to a Remote, and how to build a Remote that accepts each kind of credentials.
---

# Authentication

Every request to a Remote, except discovery and the token exchange, carries a token in an `Authorization: Bearer <token>` header. Rulelink finds that token in four places, in this order. The first one found is used.

| Order | Credentials                    | For                         |
| ----- | ------------------------------ | --------------------------- |
| 1     | `RULELINK_TOKEN` with `RULELINK_TOKEN_URL` | CI and other programs |
| 2     | the identity of a CI job       | CI, with no stored secret   |
| 3     | the session of `rulelink login` | people, through OpenID Connect |
| 4     | an SSH key                     | people who use SSH for Git  |

Add `--verbose` to any command to see which credentials it used. When none is found, or the Remote refuses the token, the command stops with exit code `4` and says how to authenticate.

## Technical token

`RULELINK_TOKEN` holds a token the Remote issued, sent as it is. Set `RULELINK_TOKEN_URL` to the URL of the Remote that issued it, as `[remote] url` writes it:

```bash
RULELINK_TOKEN_URL=https://rules.acme.io RULELINK_TOKEN="$REMOTE_TOKEN" rulelink check
```

Rulelink sends the token only when `RULELINK_TOKEN_URL` names the `url` of `[remote]` in `rulelink.toml`. A repository, or a pull request, that points `[remote]` at another host therefore never receives it. When `RULELINK_TOKEN` is set and `RULELINK_TOKEN_URL` is missing or names another Remote, the command stops with exit code `2` and sends nothing; no other credentials are tried. Keep the token in the secret store of your CI.

For a server author: a technical token is any opaque string your Remote accepts. Rulelink never reads it.

## Identity of a CI job

Many CI systems give each job an identity token: a short-lived OpenID Connect token, signed by the CI, that says which repository and branch the job runs for. When the [discovery document](contract.md#discovery) gives an `oidc.token_exchange`, Rulelink exchanges that token for a short-lived token of the Remote, used for this command only. The CI then stores no secret.

Rulelink takes the identity token from the first of these:

- `RULELINK_ID_TOKEN`, a variable you fill with the token your CI issues, such as `id_tokens` in GitLab CI/CD. Its only audience must be the `url` of `[remote]`, with the host in lower case, and without a default port (`:443`) or a trailing `/`. Rulelink reads the audience before it sends anything: when it is missing, names another Remote or comes with a second one, the command stops with exit code `2` and sends nothing. A branch that points `[remote]` at another host therefore never draws the token there.
- GitHub Actions, in a job with the permission `id-token: write`. Rulelink asks GitHub for a token whose audience is the `url` of `[remote]`. You set no variable.

[Run Rulelink in CI](../guides/run-rulelink-in-ci.md#use-a-remote) shows both.

`RULELINK_TOKEN` wins over the identity of the job: remove it from the job to use the identity. When the Remote refuses the identity, Rulelink tries the next credentials, and the error gives the reason of the Remote if none is found. When GitHub or the Remote cannot be reached for the exchange, or fails, Rulelink also tries the next credentials. If none is found, commands that read use the [last state read](README.md), as when the Remote itself cannot be reached.

For a server author: see [Exchange the identity of a CI job](contract.md#exchange-the-identity-of-a-ci-job).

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
