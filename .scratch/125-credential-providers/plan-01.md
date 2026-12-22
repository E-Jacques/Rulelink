# Plan 01: credentials as an ordered list of providers (#125)

A refactor: no command, message, exit code or file changes. The existing unit and e2e tests (`remote`, `remote_auth`) are the feedback loop, and stay unchanged. `docs/public/remote/authentication.md` already describes the order, so it does not change.

## Interface

In `adapters/remote/src/auth.rs`:

```rust
trait CredentialProvider: Send + Sync {
    async fn credentials(&self, settings: &RemoteSettings) -> Outcome;
}
enum Outcome { Found(Credentials), Absent, Expired(String), Unreachable(String), Refused(RemoteError) }

fn providers(http: &Http, environment: &Environment, discovery: &Value) -> Vec<Box<dyn CredentialProvider>>;
async fn find(providers: &[Box<dyn CredentialProvider>], settings: &RemoteSettings) -> Result<Credentials, Fetch>;
```

`providers` is the only place that knows the order. Each provider is one file in `auth/`: `TokenVariable`, `LoginSession`, `SshKey`.

One sentence: `find` gives the credentials of the first provider that has some.

| outcome       | `find`                                                            |
| ------------- | ----------------------------------------------------------------- |
| `Found`       | stops with the credentials                                        |
| `Refused`     | stops with the error: no later provider is asked                  |
| `Absent`      | goes on                                                           |
| `Unreachable` | goes on; if nothing serves, the cache stands in                   |
| `Expired`     | goes on; if nothing serves or is unreachable, "run `rulelink login`" |

Differences from the sketch in the issue:

- `CredentialSource` is a label the provider gives, not an enum: a variant per provider would make a new provider touch a second type.
- `find` returns `Fetch`, which already separates "the cache can stand in" from an error. `Operation::RenewSession` only existed to build an error that `Fetch` took apart again without showing it, so it goes.
- `Expired` carries the whole clause for the user, so `find` does not name `rulelink login` and a new provider words its own.
- `Environment` is a copy of the process's variables, not one field per setting: a new provider reads its own variables without changing it.

The crate is not on crates.io yet, so these public changes break no one.

## Misuse

- Reading the process environment below `connect`, `login` and `logout`: `Environment::read` is the only call to `std::env`, and the folders and the session store ask for an `&Environment`.
- Printing secrets: `Environment` has no `Debug`.
- An invalid `RULELINK_SESSION_STORE` with a `RULELINK_TOKEN` set: still ignored, because `LoginSession` reads it only when asked.

## Smells

Fixed: environment read deep in the adapter (deferred from #109); three result shapes translated by `find`; an operation invented for an error nobody sees.

## input-boundaries

No new input. The variables keep their checks: `RULELINK_TOKEN` trimmed and not blank, `RULELINK_TOKEN_URL` parsed and never echoed when invalid, `RULELINK_SESSION_STORE` closed. Names stay case-insensitive on Windows, as `std::env::var` is.

## DRY

Looked for an existing environment type: `external-services::jira_api` takes a lookup function for one call. Here three functions and the folders share the values, so a value fits better.

## Dependent tickets

| ticket | reuses | missing |
| ------ | ------ | ------- |
| #126 workload identity | the trait, `Environment` for the CI's variables, `providers` with the discovery document and the HTTP client | its place in the order (open question of #126); its mention in the advice of `RemoteError::Unauthenticated` |
