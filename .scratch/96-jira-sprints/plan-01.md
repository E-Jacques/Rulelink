# Plan 01: `jira_api` sprints of a board, issues of a sprint (#96)

## Interface

```rust
jira.sprints(board: u64).await? -> Vec<Sprint { id, name, state: SprintState }>   // active, future, closed
jira.sprint_issues(sprint: u64).await? -> Vec<Issue>                              // key, summary, url, text
```

Both editions use the Agile API (`/rest/agile/1.0`): one path builder, `agile()`, beside `api()` (review finding 13 of #94).

## Misuse

- Board and sprint identifiers are numbers: a typed `u64`, nothing to escape in the path.
- Sprint pages stop on `isLast` or on an empty page, so a wrong `isLast` cannot loop for ever.

## Reuse

The `startAt`/`total` loop of the Data Center search becomes `issues_by_offset`, used by the search and by `sprint_issues`. Authentication, retries and errors are those of `Http`. A `403` on a board is `Rejected`, not refused credentials (fixed in #94).

## Dependent tickets

| ticket                   | reuses                                                                    | missing here |
| ------------------------ | ------------------------------------------------------------------------- | ------------ |
| #98 `jira-ticket-import` | `sprints`, `sprint_issues` (with descriptions, so the memo can hold them) | —            |

## input-boundaries

- Unknown board or sprint: Jira's `404` and its message, as `Rejected`. Test: wiremock.
- Unknown sprint state: kept as `Other(name)`, listed last.
