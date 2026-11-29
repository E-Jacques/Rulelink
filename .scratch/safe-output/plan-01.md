# Plan: the presenter owns safe output

Candidate 2 of the architecture review of 2026-11-29. No ticket. Stacked on #70, as both change `where`.

## Interface

`Presenter` says what kind of text is written, and escapes it:

| Call | Text | Escaped |
| --- | --- | --- |
| `log` | one line of a result | every control character |
| `json` | a report it serialises | control characters JSON lets a string hold raw, as `\u` escapes |
| `help` | help and version, written by this program | nothing |
| `warn` | one line about `rulelink.toml` | every control character |
| `error` | why the command failed, maybe several lines | every control character but line break (`\n`, `\r\n`) and tab |

`rulelink_check::Finding::location` gives the file and line of a Finding to both report formats.

- **Misuse:** the call a handler reaches for first, `log`, is the safe one.
- **Ownership:** escaping is the CLI's; where a Finding is located belongs to `check`.
- **One sentence:** the presenter writes each kind of message safely to its stream.
- **Smells:** every caller had to remember to escape (fixed); the human and JSON reports located a Finding differently (fixed).
- **DRY:** the two escapers of `check`'s command move into the presenter. The one in `adapter-sdk` stays: it makes a `Problem` one line for every surface.

## Input boundaries

The untrusted inputs are rule titles, file names, arguments repeated in errors and TOML parser reports. Each printing path has an end-to-end or unit test. The file name test runs on Unix only, as Windows refuses such names.

## Visible changes

- The human `check` report names the rules file from the project root with `/`, as the JSON report does, whatever `source.path` writes.
- `rules format` goes through `log`; its path is escaped.

## Dependent tickets

| Ticket | Reuses | Still missing |
| --- | --- | --- |
| #20 `context` | `Presenter::json` for its JSON output, `log` for its one-line values | its own report type and schema; a statement may hold several lines, which needs a new escaped call that keeps them and indents the continuation lines. `help` must not be used for it |
| #21 import | `log` for imported text | refusing control characters on input; hand edits still reach output |

## Not in this change

- An error keeps its line breaks, so a value it quotes (a key of the rules file, an argument, a file name) can still add a line to the error output. Closing this needs a choice: indent continuation lines, which changes how errors look, or escape each value where its message is built. Not decided; no ticket.
- Unicode direction characters and line separators (U+2028, U+2029) are not control characters and pass through. This affects #20 and #21.
- An argument that is not valid UTF-8 still panics (exit 101), as before.
- The LSP surface is a stub and writes its failure directly.
