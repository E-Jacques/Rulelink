# Plan 01: `rulelink lsp` opens a project and follows its open documents (#137)

## Library

`async-lsp`, which dossier 08 allows beside `tower-lsp-server`. Notifications are handled one by one in the order received, which incremental document changes need; the handshake states and the death of the client process are covered, without `unsafe`.

Two traps, each with an e2e test:

- tokio's standard input reads on a thread that the runtime waits for when it stops: after `exit`, the process would stay until the editor closes the pipe. `main` ends the runtime with `shutdown_background`, which also covers address lookups.
- By default an unknown notification stops the main loop. So does a known one it cannot read. Ours are ignored and logged.

## Interface

- `LspEntrypoint` (public, unchanged): what `main` runs for `rulelink lsp`.
- `Documents`: `open(uri, text)`, `change(uri, changes)`, `close(uri)`, `text(uri)`.
- `positions`: every conversion goes through a byte offset, `lsp_to_offset` / `offset_to_lsp` and `rulelink_to_offset` / `offset_to_rulelink`. Rulelink and LSP do not split lines alike (LSP also ends a line at a lone CR), so converting line numbers directly would be wrong.
- `Folders`: `open`, `opened`, `close`.

## Misuse

- A change for a document that is not open: ignored, nothing is created.
- A folder closed while its project opens: the opening runs to its end (a renewed session must be saved), and a late result for an unknown folder is dropped.
- A position past the end of a line or of the text: clamped, as the protocol says for a line.

## Ownership

`rulelink-app` opens the project and words the reason; `crates/lsp` translates. `clap` in `crates/cli` owns the command line, so `rulelink lsp --help` and a wrong argument behave as for any command.

## Input boundaries

| input | check |
| --- | --- |
| Command line | No argument; anything else is a usage error, exit code 2 |
| Folder URI | Only `file:` URIs with a path; others are ignored with a log message |
| Remote named by a folder | Contacted only if somebody chose to use it on this machine: state read before, session, or token given for it (`Workspace::open_known`) |
| Messages | One that cannot be read is logged; a bad change also forgets the document |
| `rulelink.toml`, Source | Read by `rulelink-app`, with its own checks |
| Positions | Clamped, never a panic; property-tested |
| Message length | Not bounded: the peer is the editor that started the process, with the same rights |

## Smells

Found and avoided: a second reader of the command line in `main` that accepted anything after `lsp`.

## DRY

Reused `Workspace::open` and `rules::select`. No other code converts positions.

## Dependent tickets

| ticket | reuses | missing |
| --- | --- | --- |
| #138 | `Documents::text`, positions, the opened project | Column of an Identifier: planned there |
| #139 | the same, and `Folder::Failed` apart from `NotAProject` | - |
| #140 | `Folders::open` to open again | Watching files; clearing a reported error; keeping the last good project during and after a failed reload |
| #141 | The error shown by the standard `window/showMessage` | A request or notification for its ready/error status bar item: to add there |
