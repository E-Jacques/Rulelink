---
title: Remote contract
description: Learn what a server must answer to be a Remote, endpoint by endpoint, so that you can build one in any language.
---

# Remote contract

A Remote is an HTTP server that answers JSON. Rulelink publishes the contract as an OpenAPI 3.1 document, [`schemas/remote.openapi.json`](https://github.com/E-Jacques/Rulelink/blob/main/schemas/remote.openapi.json), next to its other schemas. This page explains it. The contract has version `1`.

All paths below start at the `url` of `[remote]`, such as `https://rules.acme.io`. `{tenant}` and `{project}` are `remote.tenant` and `remote.project` of `rulelink.toml`.

## General rules

- Serve HTTPS. Rulelink accepts plain `http://` only for a Remote on the same machine (`localhost`, `127.0.0.1`, `[::1]`), for tests.
- Every request but discovery and the token exchange carries `Authorization: Bearer <token>`. See [Authentication](authentication.md).
- You may add keys to any answer: Rulelink ignores the keys it does not know. The Rules are the exception: they follow the [rules file format](../concepts/rule-format.md) exactly.
- Rulelink waits up to 30 seconds for an answer.

## Discovery

`GET /.well-known/rulelink`, without authentication.

```json
{
  "contract": 1,
  "ssh": { "address": "git@rules.acme.io" },
  "oidc": {
    "issuer": "https://id.acme.io",
    "client_id": "rulelink-cli",
    "token_exchange": "https://rules.acme.io/oauth/token"
  }
}
```

| Key              | Required | Meaning                                                        |
| ---------------- | -------- | -------------------------------------------------------------- |
| `contract`       | yes      | The version of the contract the Remote follows. Only `1` exists. |
| `ssh.address`    | no       | Where `ssh` connects to ask for a token: `host` or `user@host`, where `host` is the host of `remote.url`, written with letters, digits, `.`, `-` and `_` only. Any other address is ignored. |
| `oidc.issuer`    | no       | The OpenID Connect issuer people sign in with. Its configuration must name the same `issuer`, and every endpoint it lists must be `https://`. |
| `oidc.client_id` | no       | The public client `rulelink login` uses. Required with `issuer`. |
| `oidc.token_exchange` | no  | Where a CI job exchanges its identity token for a token of the Remote. It must have the scheme, host and port of `remote.url`; Rulelink sends nothing to any other address. It does not need `issuer`. |

Rulelink reads it before it authenticates. A `contract` other than `1` stops every command with exit code `4`.

## Exchange the identity of a CI job

`POST` to the URL of `oidc.token_exchange`, without authentication: the identity token is in the body. It is an OAuth 2.0 Token Exchange ([RFC 8693](https://www.rfc-editor.org/rfc/rfc8693)), sent as `application/x-www-form-urlencoded`:

| Parameter            | Value                                                          |
| -------------------- | -------------------------------------------------------------- |
| `grant_type`         | `urn:ietf:params:oauth:grant-type:token-exchange`              |
| `subject_token`      | The identity token of the job, a signed JWT.                   |
| `subject_token_type` | `urn:ietf:params:oauth:token-type:id_token`                    |
| `resource`           | What the token is for: `<remote.url>/v1/tenants/{tenant}/projects/{project}`. |

Before you answer, check the signature of the token against the keys of an issuer you trust, its expiry, that its `aud` is the URL of your Remote without a trailing `/`, and that its claims, such as the repository and the branch, may use this project. Which ones may is your policy: Rulelink does not know it, and checks neither the signature nor the claims but `aud`.

Answer `200` with a token valid for a few minutes:

```json
{
  "access_token": "eyJhbGciOi...",
  "issued_token_type": "urn:ietf:params:oauth:token-type:access_token",
  "token_type": "Bearer",
  "expires_in": 300
}
```

Refuse with `400` and an OAuth error, not the [error format](#errors) of the other endpoints. Rulelink shows both keys to the person:

```json
{ "error": "invalid_request", "error_description": "The branch feature/x of acme/shop may not use payments." }
```

## Read the state

`GET /v1/tenants/{tenant}/projects/{project}/state`

```json
{
  "rules": {
    "format": 1,
    "sequences": { "PAY": 2 },
    "rules": [
      { "id": "PAY-001", "title": "Refunds", "statement": "A refund never exceeds the payment.", "status": "validated" }
    ]
  },
  "levels": { "orphan-rule": "error" }
}
```

- `rules` is a rules file: the Rules and the `sequences` record that numbers them. The Remote allocates Identifiers, so it chooses the prefix.
- `levels` sets the level of each Finding the project changes, by name, as `[check.levels]` does. Send `{}` to keep every default.

Every command reads it once. A missing `rules` or `levels`, Rules of the wrong shape, an unknown level, or a level a Finding cannot have (such as `off` for `duplicate-id`) stops every command with exit code `4`.

## Create a Rule

`POST /v1/tenants/{tenant}/projects/{project}/rules`, used by `rulelink rules add`.

```json
{ "rule": { "title": "Refunds", "statement": "A refund never exceeds the payment.", "related": ["PAY-001"] } }
```

The Rule has no Identifier and no status: allocate a new Identifier, never one already used, and store the Rule as `proposed`. Answer `201` with the Rule as stored:

```json
{ "rule": { "id": "PAY-003", "title": "Refunds", "statement": "A refund never exceeds the payment.", "status": "proposed", "related": ["PAY-001"] } }
```

## Replace a Rule

`PUT /v1/tenants/{tenant}/projects/{project}/rules/{id}`, used by `rules edit`, `rules approve`, `rules reject` and `rules obsolete`. The body is the whole Rule after the change, in the same form as the answer above. Rulelink has already checked the change against the Rules it read. Answer `200` with the Rule as stored, or refuse it, for example with `403` when this person may not approve Rules.

## Receive candidate Rules

`POST /v1/tenants/{tenant}/projects/{project}/candidates`, used by Recipes that import Rules.

```json
{
  "candidates": [
    { "label": "FAC-11", "rule": { "title": "An invoice is numbered without gaps", "statement": "An invoice is numbered without gaps" } },
    { "label": "FAC-12", "rule": { "title": "Every invoice has a number", "statement": "Every invoice has a number" } }
  ]
}
```

Create each new candidate as a `proposed` Rule, and skip each one whose statement is already a Rule's. Answer `200` with one result per candidate, in the same order, each with either `created` or `duplicate_of`:

```json
{
  "results": [
    { "label": "FAC-11", "title": "An invoice is numbered without gaps", "created": "PAY-004" },
    { "label": "FAC-12", "title": "Every invoice has a number", "duplicate_of": "PAY-001" }
  ]
}
```

## Receive a check result

`POST /v1/tenants/{tenant}/projects/{project}/results`, sent by every `rulelink check`.

```json
{
  "report": { "schema": "rulelink/check-report/v1", "findings": [], "totals": { "errors": 0, "warnings": 0 } },
  "commit": "9fceb02d0ae598e95dc970b74767f19372d61af8",
  "uncommitted": false
}
```

- `report` is what `rulelink check --format json` prints, as its [published schema](https://github.com/E-Jacques/Rulelink/blob/main/schemas/check-report.schema.json) describes.
- `commit` is the SHA of the last commit, or `null` outside a Git repository.
- `uncommitted` says whether at least one scanned file differs from that commit or is not in it.

Nothing else is sent: you know who sent it from the token. Answer `202`. Rulelink ignores the body. A failure here is only a warning for the person: it never changes the exit code of `check`.

## Errors

Answer an error with a status of `400` or more and this body:

```json
{ "error": { "code": "forbidden", "message": "You may not approve Rules of payments: ask a maintainer of the project." } }
```

Write `message` in English, as one sentence that says what failed and what to do: Rulelink shows it to the person. Rulelink handles these cases:

| Status | `code`             | Meaning for Rulelink                                                               |
| ------ | ------------------ | ---------------------------------------------------------------------------------- |
| `401`  | `unauthenticated`  | No token, or the token is refused: Rulelink says how to authenticate.               |
| `403`  | `forbidden`        | The request is refused for this identity.                                          |
| `404`  | `not_found`        | No such Tenant, project or Rule.                                                   |
| `501`  | `not_implemented`  | The Remote does not do this. A command whose purpose it is stops; `check` only warns when its result is refused this way. |
| `502`, `503`, `504` | any   | The Remote cannot answer now: a read uses the cached state.                        |

Any other error stops the command with exit code `4` and your message.

## Related

- [Authentication](authentication.md)
- [Set up a Remote](README.md)
- [Rule format](../concepts/rule-format.md)
- [Findings](../concepts/findings.md)
