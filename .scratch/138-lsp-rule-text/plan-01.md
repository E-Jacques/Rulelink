# Plan: #138, the text of the cited Rules in the editor

## Interfaces

- `rulelink_link::citations(text) -> Vec<Citation { id, line, range }>`: `range` in bytes of `text`. `annotations` stays, as a view of it, so `where`, `check` and `context` do not change.
- `rulelink_app::rules::read_source(project) -> RuleSet`, already there for the application, now public. `RuleSet::find` already tells a Rule, no Rule and several Rules apart.
- `crates/lsp`: `Folders::rules_for(document)`; `rule_text` writes a hover and a hint; `session` answers the two requests.

## Decisions

- The Rules are kept in memory when the project opens. `Workspace` reads a local file at each call: that would be a blocking read on the message loop at each hover. #140 replaces the kept Rules.
- Ranges are bytes, not lines and columns: Rulelink and the protocol do not agree on what ends a line. The conversions between line/character positions and offsets, written for this ticket in #137, have no caller left and are removed.
- Hints are asked for before the project is read: the server asks for a refresh once it is.
- A nested folder that is a project hides the one around it, even while it opens or when it failed. One that is not a project hides nothing.

## Input boundaries

| input | check |
| --- | --- |
| Position, range | Clamped; a position past the end of a line is on no Identifier |
| Document that is not open, or in no project | No answer (`null`), not an error |
| Text of a Rule | Control and direction characters escaped; Markdown escaped, property-tested against a Markdown parser; one line in a hint, none for a blank title |
| Length of a Rule | Hint shortened. Hover not bounded: the Source limits it, and editors scroll |

## DRY

Reused `RuleSet::find` and the sentence of `SharedIdentifier`. `visible` serves the hover, the hint and the error output. The CLI presenter and `adapter-sdk` have a like loop, without the direction characters: one helper for the workspace is a ticket of its own.

## Dependent tickets

| ticket | reuses | missing |
| --- | --- | --- |
| #139 | `citations`, `Folders`, `RuleSet::find`, the byte range conversion | States when the Rules were never read (`Folder::Failed`) |
| #140 | The refresh of the hints; the kept Rules, to replace | - |
| #142 | Hover and hints, shown by any client | - |
