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

## One sentence

`jira-ticket-import` asks a sprint of the configured board, then issues of that sprint, and imports the Rules written in them as `jira-import` does.

## Interface

`JiraTicketImport` implements `Recipe`; nothing else is public. Questions: `sprint` (choice, one, id = the sprint number), `issue` (choice, several, id = the issue key).

## Misuse

- An Answer naming something not offered is refused by the Recipe, never trusted: the memo is the list it is checked against.
- The issue memo names its sprint, so issues of one sprint can never be checked against another.

## Ownership

The Recipe owns the memos (their JSON shape is private to it); `JiraSource` owns the connection and the extraction; the runner owns the history.

## Smells watched

Duplication with `jira-import` (the final import Step is `JiraSource::import`); ids parsed back from text (sprint ids kept as numbers).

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
