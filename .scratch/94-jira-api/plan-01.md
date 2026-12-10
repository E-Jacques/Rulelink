# Plan 01: `jira_api` search by JQL (#94)

Design: `docs/architecture/05-import.md` §3, §4.3, §4.4; `11-recipes.md` §4.5.

## Interface

```rust
let jira = JiraClient::connect(JiraConfig::new(url, email_var, token_var)).await?; // detects, reads env, checks /myself
jira.edition() -> Edition
jira.search(jql).await? -> Vec<Issue { key, summary, url, description }>   // every page, plain text
JiraError::{MissingCredentials, CredentialsRefused, InvalidUrl, Unreachable, Rejected, InvalidResponse}
```

## Misuse

- `connect` does detection, credential reading and the credential check in one call: a client that exists has working credentials.
- Credentials are read through `env` (`connect_with`) so tests never touch the process environment; secrets never appear in `Debug`.
- Variable names are given by the caller: the crate knows nothing of Rulelink (`RULELINK_JIRA_*` is chosen by the Recipe in #97).

## Ownership

| decision | owner |
| --- | --- |
| Endpoints, pagination, auth, retry, text conversion | `external-services::jira_api` |
| Which variables, which URL, page size, timeout | the Recipe settings (#97) |
| Error category in Rulelink | the Recipe maps `JiraError` to `RecipeError` (#97) |

## Smells checked

Primitive obsession: URL kept as validated `String` (no `url` crate, to keep the dependency list small). Catch-all: one variant per cause. Infinite pagination: a repeated `nextPageToken` is an error; Data Center stops on an empty page.

## DRY

Searched for an HTTP client or retry logic in the workspace: none. ADF and wiki conversions are new.

## Dependent tickets

| ticket | reuses | missing here |
| --- | --- | --- |
| #96 sprints and sprint issues | `Http`, `Auth`, retry, `issue()` conversion, errors | Agile endpoints |
| #97 `jira-import` | `connect`, `search`, `Issue` | mapping `JiraError` → `RecipeError` |
| #98 `jira-ticket-import` | via #96 | — |

## input-boundaries

- URL: must start with `http(s)://` and name a host; trailing `/` dropped. Test: unit.
- Env credentials: blank counts as missing, error names the variable. Test: unit and wiremock.
- Responses: unknown ADF nodes visited through children; `null` description is empty; non-JSON answer is `InvalidResponse`. `Retry-After` bounded to 60 s; retries bounded.
- Text from Jira is data: returned as is, never interpreted.
