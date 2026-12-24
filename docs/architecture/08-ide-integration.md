# 08 — IDE integration: LSP server and extensions

> The brief corrects `projet.svg`: TypeScript and the JVM cannot share one embedded library. All IDE intelligence therefore goes through an **LSP server** included in the binary (`rulelink lsp`). The VS Code and IntelliJ extensions are thin clients.
> Crates and deliverables: `rulelink-lsp`, `vscode-rulelink` extension (TypeScript, V1), `intellij-rulelink` plugin (Kotlin, V2).
> See also: [03 Linking](03-code-linking.md), [04 Checks](04-checks.md).

## 1. Role and scope

**Responsibilities**

- Show the rule behind an annotation without leaving the editor (the inline preview from `projet.svg`).
- Report unknown, obsolete or proposed references live.
- Complete identifiers after `@rule`, navigate between the code and the rule definition.
- Expose the core features (consultation, `explain`, `where`, `check`) in the IDE.

**Out of scope**

- Any business logic in the extension: it only translates IDE requests to the LSP server.
- Editing rules in a dedicated graphical interface (the JSON file stays the source; the LSP server helps edit it).

## 2. Release frame

| Feature                                                                 | MVP | V1  | V2  |
| ----------------------------------------------------------------------- | :-: | :-: | :-: |
| LSP server: hover, diagnostics, completion, definition, references      |     |  ●  |     |
| CodeLens and inlay hints (title, status)                                |     |  ●  |     |
| Code actions "annotate with…", "replace the obsolete rule"              |     |  ●  |     |
| Diagnostics in `rules.json` (schema, duplicates, unknown related rules) |     |  ●  |     |
| VS Code extension + "Rules" view + "Rules in this file" view            |     |  ●  |     |
| Distribution on the VS Code Marketplace and Open VSX                    |     |  ●  |     |
| IntelliJ plugin (LSP4IJ or the platform LSP API)                        |     |     |  ●  |
| Symbol-level CodeLens (tree-sitter)                                     |     |     |  ●  |
| Coverage view per folder                                                |     |     |  ●  |

The MVP deliberately stays CLI-only; `explain` and `where --format vimgrep` already give access from any editor.

## 3. Technical constraints

- Rust server with `async-lsp`, over stdio. It handles notifications one by one in the order received, which incremental document changes need. One process per editor; each workspace folder that directly holds a `rulelink.toml` is a project, opened on its own, so one that fails does not affect the others.
- Shared in-memory index (`Arc<LinkIndex>`), updated file by file (03, section 5.3). Target: hover and completion under 50 ms.
- The server combines the content of open (unsaved) buffers with the disk: diagnostics reflect what the user is typing.
- Expensive diagnostics (`orphan-rule`, which depends on the whole repository) are recomputed after a debounce delay (default: 500 ms after the last keystroke).
- The VS Code extension is published as one VSIX per platform (`linux-x64`, `darwin-arm64`, `win32-x64`...) with the binary bundled. The `rulelink.path` setting allows an installed binary to be used instead.
- No network call while answering a request. With a [Remote](../adr/0009-a-remote-holds-the-source-levels-and-results.md), the server reads it, or its cache, when it opens the project, in the background. It never contacts a Remote that nobody chose to use on this machine (no state read before for this project, no session, no token given for it): opening a cloned repository in an editor is not a decision to trust the server it names.

Built so far: the handshake, the projects, the open documents and the position conversions (#137); `hover` and `inlayHint` (#138). The rest of this file is the design of what follows.

- `hover` and `inlayHint` are answered from the open document and from the Rules read when the project opened, both in memory: no file, no network. They need no `LinkIndex`.
- The text of a Rule is outside text (Jira, a Remote). Whatever Markdown would read as more than text is escaped before it goes into a hover, so it cannot add a link, an image, HTML or a command. Nothing else is, because some editors (Neovim) show the backslashes. An editor that makes a link of any bare domain (`example.com`) still does, as it would in a comment of the code. Characters that change the direction of the text are escaped too: they could reorder the code beside a hint. A client that does not announce Markdown receives plain text.
- A document belongs to the deepest open folder that is a project and contains it.
- Editors ask for hints as soon as a document opens, often before its project is read. The server then asks them to refresh (`workspace/inlayHint/refresh`), if they can.

## 4. Detailed design

### 4.1 Server — **Facade** + **Adapter**

```mermaid
classDiagram
    class LanguageServer {
        <<interface>>
        +initialize()
        +hover()
        +completion()
        +goto_definition()
        +references()
        +code_lens()
        +code_action()
        +did_change()
    }
    class RulelinkLsp {
        -workspaces: Map~Url, WorkspaceState~
        -client: Client
    }
    class WorkspaceState {
        -facade: Rulelink
        -rules: CachedSource
        -index: IndexStore
        -documents: DocumentStore
        -debouncer: Debouncer
    }
    class LspMapper {
        +to_lsp_diagnostic(finding) Diagnostic
        +to_lsp_location(location) Location
        +to_lsp_edit(text_edit) TextEdit
        +position_to_offset(doc, pos) usize
    }
    LanguageServer <|.. RulelinkLsp
    RulelinkLsp o-- WorkspaceState
    RulelinkLsp ..> LspMapper
    WorkspaceState --> Rulelink : facade from 09
```

- `RulelinkLsp` **adapts** the LSP protocol to the `Rulelink` facade (09).
- `LspMapper` converts domain types (1-based lines, columns in characters) to LSP types (0-based lines, columns in UTF-16 code units by default). This is a classic source of bugs: it is isolated and covered by property tests. In the code, this is the `positions` module of `rulelink-lsp`. LSP also ends a line at a lone carriage return, which the Annotation scan does not, so the scan gives byte offsets and `positions` converts those.

### 4.2 Reactivity — **Observer**

```mermaid
sequenceDiagram
    autonumber
    participant ED as Editor
    participant LSP as RulelinkLsp
    participant DS as DocumentStore
    participant IS as IndexStore (03)
    participant DP as DiagnosticsPublisher
    participant CL as CodeLensRefresher

    ED->>LSP: textDocument/didChange(src/vat.rs)
    LSP->>DS: applies the change
    LSP->>IS: update_file(src/vat.rs, content)
    IS-->>DP: on_index_changed(delta)
    IS-->>CL: on_index_changed(delta)
    DP->>DP: "links" checks on the file (immediate)
    DP-->>ED: publishDiagnostics(src/vat.rs)
    DP->>DP: global checks after debounce (orphan-rule)
    DP-->>ED: publishDiagnostics(rules.json)
    CL-->>ED: workspace/codeLens/refresh
```

> Change watching and Rule positions are not part of the storage traits. They are designed with editor support, as separate traits, and watching must not assume that the storage is a file (02, sections 3 and 5.1). The behaviour below depends on them.

When `rules.json` changes (on disk or in a buffer), `CachedSource` (02) reloads and notifies the same observers: a rule that becomes `obsolete` immediately shows a warning on all of its open annotations (`RL002`, at its default level).

### 4.3 LSP features

| LSP request                                                   | Behaviour                                                                                                                               | Component called |
| ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- | ---------------- |
| `hover` on an identifier after `@rule`                        | Title, status, statement, scope, the Rule that supersedes it. Later: labels, links to the other locations                               | 01, 03           |
| `completion` after `@rule `                                   | Sorted identifiers: rules already cited in the file, then text close to the current symbol, then natural order. Obsolete rules excluded | 01, 03           |
| `definition` on an identifier                                 | Opens `rules.json` at the rule's line (positions from 02)                                                                               | 02               |
| `references` on an identifier, or on the `id` in `rules.json` | Every location (`where`)                                                                                                                | 03               |
| `publishDiagnostics`                                          | RL001, RL002, RL005, RL006, RL009 in the code; RL003, RL004, RL1xx in `rules.json`                                                      | 04               |
| `codeLens`                                                    | Above an annotation: "RULE-042 · validated · 3 locations". In `rules.json`: "3 locations · 1 test" or "no code"                         | 01, 03           |
| `inlayHint`                                                   | Short title after the identifier, can be disabled                                                                                       | 01               |
| `codeAction`                                                  | "Annotate with a rule…", "Replace RULE-007 (obsolete) with RULE-042", "Add an unknown identifier as a proposed rule"                    | 03, 01           |
| `workspace/symbol`                                            | Rule search by identifier or title                                                                                                      | 01               |
| `documentSymbol` in `rules.json`                              | File outline by application, module, rule                                                                                               | 01               |

Rulelink-specific requests (`rulelink/` prefix), used by the extension's views:

| Method                 | Parameters | Result                               |
| ---------------------- | ---------- | ------------------------------------ |
| `rulelink/listRules`   | `filter?`  | Rules with status and location count |
| `rulelink/explainFile` | `uri`      | Output of `context`                  |
| `rulelink/whereRule`   | `ids`      | Output of `where`                    |
| `rulelink/runCheck`    | `changed?` | Full report                          |
| `rulelink/status`      | —          | Coverage, for the status bar         |

### 4.4 VS Code extension — **Proxy** for the server

```mermaid
classDiagram
    class Extension {
        +activate(context)
        +deactivate()
    }
    class ServerLauncher {
        +resolveBinary() path
        +start() LanguageClient
    }
    class RulesTreeProvider {
        +getChildren(element)
        +refresh()
    }
    class FileRulesTreeProvider
    class StatusBarItem
    class Commands {
        +runCheck()
        +explainCurrentFile()
        +whereRule()
        +annotateSelection()
        +openRule(id)
    }
    Extension --> ServerLauncher
    Extension --> RulesTreeProvider
    Extension --> FileRulesTreeProvider
    Extension --> StatusBarItem
    Extension --> Commands
    RulesTreeProvider ..> ServerLauncher : rulelink/listRules
```

The extension is a local **proxy** for the server: every view and command delegates to the LSP client (`vscode-languageclient`). It never reads `rules.json` itself.

| VS Code element           | Content                                                                                                                  |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| "Rules" view (side bar)   | Application → module → rule tree, status icon, filter                                                                    |
| "Rules in this file" view | Rules cited in the active editor                                                                                         |
| Status bar                | "Rulelink: 94/118 linked"; click: run `check`                                                                            |
| Commands                  | `Rulelink: Run check`, `Explain current file`, `Where is rule…`, `Annotate selection with rule…`, `Open rule definition` |
| Settings                  | `rulelink.path`, `rulelink.inlayHints.enabled`, `rulelink.diagnostics.debounceMs`, `rulelink.trace.server`               |
| Activation                | Presence of `rulelink.toml` in the workspace                                                                             |

### 4.5 IntelliJ plugin (V2)

Same principle: a thin LSP client, in Kotlin. Two integration options:

| Option                     | Advantage                                                           | Limitation                                                |
| -------------------------- | ------------------------------------------------------------------- | --------------------------------------------------------- |
| LSP4IJ (Red Hat)           | Also works on Community editions, supports CodeLens and inlay hints | Depends on a third-party plugin                           |
| JetBrains platform LSP API | Native, maintained by JetBrains                                     | Availability and feature coverage vary by IDE and edition |

Recommendation: LSP4IJ, to cover IntelliJ IDEA Community, which part of the Java teams use. The "Rules" view is a `ToolWindow` fed by `rulelink/listRules`.

## 5. Entry points

| Entry point         | Description                                                             | Release |
| ------------------- | ----------------------------------------------------------------------- | ------- |
| `rulelink lsp`      | Starts the server over stdio. It takes no option yet; `--log-file <F>` and `--root <DIR>` are planned | V1      |
| `vscode-rulelink`   | VS Code Marketplace and Open VSX extension                              | V1      |
| `intellij-rulelink` | JetBrains Marketplace plugin                                            | V2      |
| Other editors       | Neovim, Helix, Zed, Emacs: documented LSP configuration, no extension   | V1      |

Example Neovim configuration:

```lua
vim.lsp.config("rulelink", { cmd = { "rulelink", "lsp" }, root_markers = { "rulelink.toml" } })
vim.lsp.enable("rulelink")
```

## 6. Interactions

```mermaid
flowchart LR
    VSC["VS Code"] -->|"LSP stdio"| LSP["rulelink lsp"]
    IJ["IntelliJ V2"] -->|"LSP stdio"| LSP
    NV["Neovim, Helix, Zed"] -->|"LSP stdio"| LSP
    LSP --> FAC["Facade (09)"]
    LSP --> IS["IndexStore (03)"]
    LSP --> CS["CachedSource (02)"]
    LSP --> CHK["Checks (04)"]
```

## 7. Tests and acceptance criteria

- End-to-end server tests with a test LSP client: typing → diagnostic, completion, definition, file rename scenarios.
- Position conversion tested on lines containing emoji and characters outside the Basic Multilingual Plane.
- On a 50,000-file repository: hover and completion under 50 ms, startup with a cached index under 2 s.

## 8. Open points

No open points remain. One option was considered and rejected.

- **Renaming a rule identifier (`textDocument/rename`)**: rejected. An identifier is immutable once committed, and a rename would break the references of other branches and of published exports. To change a rule, the IDE offers "make obsolete and replace" instead. A reference left in the code is reported: an error for a `rejected` rule (`RL009`), a warning by default for an `obsolete` one (`RL002`, see [04](04-checks.md)).
