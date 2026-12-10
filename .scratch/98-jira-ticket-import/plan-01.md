# Plan 01: the `jira-ticket-import` Recipe (#98)

## Flow (Memento: the history decides the next Step)

```text
next(history)
  no sprint Answer  → sprints(board) → Ask sprint (Choice, one), memo = sprints offered
  sprint not offered → Reject sprint
  no issue Answer   → sprint_issues(sprint) → Ask issue (Choice, several), memo = issues with text
  issue not offered → Reject issue ("FAC-9 is not an issue of Sprint 41; choose among: …")
  else              → candidates of the chosen issues → import → Done(summary)
```

The memos hold what Jira returned, so each list is read once per run, also when a Question is asked again after a Reject (the runner keeps the first memo, #93).

## Reuse

From #97: `jira_settings!` (with the Recipe's own `Board`), `JiraSource` (`prepare`, `candidates`), `Proposals::from_candidates`, `import`, `summary`. From #96: `sprints`, `sprint_issues`.

## input-boundaries

| input              | check                          | error                         | test |
| ------------------ | ------------------------------ | ----------------------------- | ---- |
| `board`            | required integer from 1        | config error naming the key   | e2e  |
| unknown board      | Jira's `404` / `400` (Kanban)  | exit 4 naming the board       | —    |
| `sprint`           | one of the sprints offered     | Reject (asked again / exit 2) | e2e  |
| `issue`            | each one of the issues offered | Reject (asked again / exit 2) | e2e  |
| empty board/sprint | nothing to choose from         | Done, "nothing to import"     | —    |
| unknown `--answer` | runner warning, run goes on    | warning                       | e2e  |

## Dependent tickets

None.
