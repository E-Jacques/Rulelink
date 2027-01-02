# 11 — Recipes

> A Recipe is a sequence of Steps that the core runs to reach a result: import Rules, export them, change them. It guides a person through the choices that cannot be written in advance, such as which Jira issue of a sprint to import. Every import is a Recipe from V1.
> Crates: `rulelink-adapter-sdk` (module `recipe`: the contract), `rulelink-app` (runs Recipes), `rulelink-cli` (asks Questions in the terminal), `rulelink-external-services` (clients of outside services, module `jira_api` first), `rulelink-recipes` (the built-in Recipes).
> See also: [ADR-0008](../adr/0008-recipes-are-step-sequences-driven-by-the-core.md), [02 Sources](02-sources-of-truth.md), [05 Import](05-import.md), [09 Configuration](09-project-configuration.md).

## 1. Role and scope

**Responsibilities**

- Run a Recipe by its identifier, from its settings to its result.
- Pass each Question of the Recipe to the application, which asks it in its own way, and pass the Answer back.
- Take Answers given in advance (`--answer`) before asking anyone.
- Give the Recipe the project's Source.

**Invariants**

- A Recipe never talks to the application or the person: every Question, warning and refusal goes through the core.
- A Recipe keeps no state between two Steps: the core holds the history.
- Rulelink only gives an Answer the shape of its Question (one text, `yes` or `no` as a boolean, option identifiers); the Recipe accepts or refuses it.
- Rulelink imposes nothing on what a Recipe writes. A Recipe that imports with the import logic of [05](05-import.md) creates only `proposed` Rules and skips known statements; one that writes the Source by other means is not bound by this.

## 2. Release frame

| Feature                                                                                      | MVP | V1  | V2  |
| -------------------------------------------------------------------------------------------- | :-: | :-: | :-: |
| `rulelink recipe exec <id>` with `--answer <id>=<value>`                                     |     |  ●  |     |
| Settings per Recipe in `rulelink.toml` (`[recipe.<id>]`)                                     |     |  ●  |     |
| Questions: choice (one or several), free text, yes/no                                        |     |  ●  |     |
| Built-in Recipes in Rust: `file-import` (replaces `import file`), Jira, CSV, GitHub, GitLab  |     |  ●  |     |
| `rulelink-external-services` crate, module `jira_api`                                                 |     |  ●  |     |
| Recipes written with the Python and TypeScript SDKs, out of process (with external adapters) |     |  ●  |     |
| `rulelink recipe list` (identifier and description of each Recipe), discovery of Recipes     |     |     |  ●  |
| Preview of a Recipe's writes (`--dry-run`)                                                   |     |     |  ●  |
| Authentication beyond environment variables (OAuth in a browser window)                      |     |     |  ●  |

## 3. Technical constraints

- Recipes are asynchronous, like adapters (`tokio`). Cancelling (Ctrl-C) stops the Recipe between two Steps.
- Credentials come only from environment variables in V1 (`RULELINK_JIRA_TOKEN`), never from `rulelink.toml`.
- Text read from outside services is data (05, section 3). A Question's text and choices are shown as given, never interpreted.
- Recipe identifiers are lower-case letters, digits and `-`, in the form `<service>-<action>`: `file-import`, `jira-import`, `jira-ticket-import`, `jira-epic-import`, `confluence-export`. They are bare TOML keys: `[recipe.jira-ticket-import]` needs no quotes.

## 4. Detailed design

### 4.1 Roles

| Role                                                                | Pattern   | Where                                              |
| ------------------------------------------------------------------- | --------- | -------------------------------------------------- |
| `Recipe`: the contract every Recipe implements                      | Strategy  | `rulelink-adapter-sdk`, module `recipe`            |
| `RecipeRunner`: calls the Recipe Step by Step and keeps the history | —         | `rulelink-app`                                     |
| History given back to the Recipe with its memos                     | Memento   | `rulelink-app`                                     |
| `Asker`: the port through which a Question reaches the person       | Adapter   | port in `rulelink-app`, terminal in `rulelink-cli` |
| `PresetAnswers`: wraps the `Asker`, answers from `--answer` first   | Decorator | `rulelink-app`                                     |
| Identifier to Recipe                                                | Factory   | `rulelink-app`                                     |
| Out-of-process Recipe, indistinguishable from a native one          | Proxy     | `adapters/external` (V1, with external adapters)   |
| Clients of outside services                                         | —         | `rulelink-external-services`                                |

The recipe contract is a module apart from `storage` in `rulelink-adapter-sdk`: a Recipe is neither a Storage adapter nor a Scanner adapter.

```mermaid
classDiagram
    class Recipe {
        <<interface>>
        +id() RecipeId
        +description() String
        +create(settings, context) Self
        +prepare() Preparation
        +next(history) Step
    }
    class RecipeRunner {
        -history: History
        +run(recipe, asker, source) Result
    }
    class Asker {
        <<interface>>
        +ask(question) Answer or Cancelled
    }
    class PresetAnswers {
        -answers: Map~QuestionId, Vec~String~~
        -inner: Asker
        +ask(question) Answer or Cancelled
    }
    class TerminalAsker
    RecipeRunner --> Recipe : next(history)
    RecipeRunner --> Asker : ask
    Asker <|.. PresetAnswers
    Asker <|.. TerminalAsker
    PresetAnswers --> Asker : delegates when no answer given
```

### 4.2 Lifecycle

1. **`id()` and `description()`.** The identifier names the Recipe on the command line and its settings block. The description says what it does, including whether it imports, exports or changes data; there is no separate type.
2. **`create(settings, context)`.** The Recipe receives only its own `[recipe.<id>]` block, validates it, and returns every problem found as errors or warnings, like `StorageAdapter::create` (02, section 5.1). It contacts nothing. The context holds the project root, the cancellation signal, the project's Source, built by the core from `rulelink.toml`, and the Identifier prefix, so that an import Recipe lets Rulelink allocate Identifiers.
3. **`prepare()`.** The Recipe checks it can work, for example that `RULELINK_JIRA_TOKEN` is set and that the Jira API accepts it. It returns `Ready`, or `NeedsAuthentication(message)`. The result is non-exhaustive so that other ways to authenticate can be added. In V1 the application shows the message and stops.
4. **`next(history)`**, called by the core until the Recipe is done (section 4.3).

### 4.3 The core drives the Recipe — **Memento**

The Recipe keeps nothing between two calls. Each `next` receives the whole history: each Question asked, its Answer, and the memo returned with it. It returns one Step:

| Step                 | What the core does                                                                                                |
| -------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `Ask(Question)`      | Takes the Answer from `--answer`, otherwise asks the person through the `Asker`, then appends both to the history |
| `Warn(message)`      | Passes it on to the application                                                                                   |
| `Reject(id, reason)` | Shows the reason and asks the Question again; stops if the refused Answer came from `--answer`                    |
| `Done(summary)`      | Ends the run; the summary is passed on to the application, which shows it in its own way                          |

Each Step may carry a **memo**: opaque data, such as the issues already listed, that the core keeps in the history without reading it, so the Recipe does not fetch it again.

Example with a GitHub milestone, then an issue:

```
next([])                                  → Ask(milestone, [v1.2, v1.3]), memo: milestones
next([milestone = v1.3])                  → Ask(issue, [#41, #42]), memo: issues of v1.3
next([milestone = v1.3, issue = #42])     → reads #42, writes its Rules → Done(2 created, 1 skipped)
```

A Recipe does its work inside a Step: it reads outside services with its own code, and writes through the Source it was given. Replaying a history on a Recipe gives the same Questions, which makes a Recipe testable with a plain history as input.

### 4.4 Questions, Answers and the summary

- Three kinds: a choice in a list, one or several as the Recipe decides; free text; yes/no. A choice has an identifier and a label.
- Each Question has an identifier, given by the Recipe and unique within it.
- An Answer has the kind of its Question: `Text(String)`, `YesNo(bool)` or `Choice(option identifiers)`. The application turns what the person typed into it (`y` into `YesNo(true)`, an option's number into its identifier), so a Recipe never reads `yes` as text.
- `--answer <id>=<value>` gives an Answer in advance. The core splits at the first `=` and, when the Question is asked, shapes the values to its kind: a text or yes/no Question takes exactly one value, and yes/no takes `yes`, `no`, `y` or `n` in any case. A value that does not fit is a refused `--answer`. Several choices repeat the flag (`--answer issue=FAC-1402 --answer issue=FAC-1410`), since an outside identifier may contain a comma; the Recipe judges the identifiers.
- An `--answer` whose identifier no Question of the Recipe uses is a warning that names the unknown identifier and the ones the Recipe uses. The run goes on.
- The person cancels (Ctrl-C, refusing to choose): the run stops. What the Recipe wrote in earlier Steps stays written.
- The summary is data, not text: a list of changes, each `Created { rule, status, title }` or `Skipped { proposal, title, same_as }`, where `same_as` is a Rule or an earlier proposal. The CLI writes one sentence per change and the totals (`Created RULE-004 (proposed): Title`, `1 created, 1 skipped`); a machine-readable output (section 8) only needs another renderer.

### 4.5 External services

A Recipe reads outside services with its own code. The `rulelink-external-services` crate holds the clients Rulelink ships, one module per service (`jira_api` first: Cloud and Data Center, see 05, sections 4.3 and 4.4). It is internal to Rulelink: Rulelink crates use it, but it is not offered to users of the Rulelink crates. It depends on no Rulelink crate, so the clients know nothing of Rules, and Rulelink defines no trait for it: a Recipe may use any other library instead. A client handles its own authentication.

### 4.6 Built-in Recipes (V1)

| Identifier                       | Description                                                | Questions                            |
| -------------------------------- | ---------------------------------------------------------- | ------------------------------------ |
| `file-import`                    | Imports a Proposals file (replaces `rulelink import file`) | `path` (text)                        |
| `jira-import`                    | Imports the Rules of the issues a JQL query returns        | `jql` (text)                         |
| `jira-ticket-import`             | Imports the Rules of issues chosen in a sprint of a board  | `sprint` (choice), `issue` (several) |
| `csv-import`                     | Imports the rows of a CSV file                             | `path` (text)                        |
| `github-import`, `gitlab-import` | Imports the Rules of chosen issues                         | to be designed                       |

The import Recipes use the import logic of 05 (extraction, reconciliation, allocation of Identifiers). A Recipe may give its own Identifiers instead; Rulelink imposes nothing on it.

## 5. API and entry points

### 5.1 CLI commands

| Command                     | Options                              | Release |
| --------------------------- | ------------------------------------ | ------- |
| `rulelink recipe exec <ID>` | `--answer <ID>=<VALUE>` (repeatable) | V1      |
| `rulelink recipe list`      | `--format`                           | V2      |

`rulelink import file` is removed in V1, a breaking change: `rulelink recipe exec file-import --answer path=<FILE>` replaces it. The `rulelink-bootstrap` Skill then imports without a preview: the person reviews each `proposed` Rule with `rules approve` or `rules reject`.

### 5.2 Configuration

```toml
[recipe.jira-ticket-import]
url = "https://acme.atlassian.net"
board = 12
```

A Recipe receives only its own block, unchecked by the configuration: the Recipe checks it in `create`, when it runs, so that a wrong block stops no other command. A block named after no Recipe is refused when the file is read. Answers are never set here.

Each Recipe has its own block, even where two need the same value: `jira-import` and `jira-ticket-import` each set `url`. A shared block was set aside: it would make one Recipe's settings depend on another's.

## 6. Interactions

```mermaid
sequenceDiagram
    autonumber
    actor Dev
    participant CLI as rulelink CLI (Asker)
    participant RUN as RecipeRunner
    participant R as jira-ticket-import
    participant J as jira_api
    participant SRC as Source

    Dev->>CLI: rulelink recipe exec jira-ticket-import
    CLI->>RUN: run(id, answers from --answer)
    RUN->>R: create(settings, context with Source), prepare()
    R->>J: check authentication
    RUN->>R: next([])
    R->>J: list sprints
    R-->>RUN: Ask(sprint), memo
    RUN->>CLI: ask(sprint)
    CLI->>Dev: Which sprint?
    Dev-->>CLI: Sprint 42
    RUN->>R: next([sprint = 42])
    R->>J: issues of sprint 42
    R-->>RUN: Ask(issue), memo
    RUN->>CLI: ask(issue)
    Dev-->>CLI: FAC-1402
    RUN->>R: next([sprint = 42, issue = FAC-1402])
    Note over R: the memo of issue already holds FAC-1402 and its text
    R->>R: extract and reconcile (05)
    R->>SRC: write proposed Rules
    R-->>RUN: Done(2 created, 1 skipped)
    RUN-->>CLI: summary
```

## 7. Tests and acceptance criteria

- A Recipe given a recorded history returns the expected Step, with no outside call when the memo holds the data.
- `--answer` given for every Question runs a Recipe with no prompt.
- An unknown `--answer` identifier prints a warning and the run goes on.
- An Answer the Recipe refuses stops the run (exit 2) when given with `--answer`; typed in the terminal, it is asked again with the memo it was first asked with, so nothing is read twice.
- `file-import` creates the same Rules from a Proposals file as `import file` did.

## 8. Open points

- **Discovery of Recipes**: how Rulelink finds Recipes other than the built-in ones, decided together with the discovery of adapters.
- **Preview**: `--dry-run` for Recipes is set aside. A Recipe writes as it runs.
- **Nobody to ask**: with no terminal (an agent, CI), a Question with no Answer is not handled; whoever runs the command gives every Answer. The global `--no-input` option (00, section 9.1) is not yet wired to Recipes.
- **Incremental cursor** of the planned Jira import (05): where a Recipe keeps it between runs.
- **JSON output** of a run (`--format json`). Exit codes reuse 00, section 9.2: `2` for an unknown Recipe, a malformed or refused `--answer` and refused input, `3` for the Source, `4` for an outside service or `NeedsAuthentication`, `130` when the person stops the run.
