# 02 — Sources of truth and adapter contract

> This component connects business rules to persistence mechanisms, as the Adapter pattern did in the original design. It also publishes the **adapter contract**, which covers all three roles: source, import, publishing.
> Crates: `rulelink-adapter-sdk` (public contract), `adapters/json`, `adapters/external`, then `adapters/jira-source` in V2.
> See also: [01 Registry](01-rule-registry.md), [05 Import](05-import.md), [06 Publishing](06-publishing-export.md).

## 1. Role and scope

**Responsibilities**

- Read the rule set from **the** declared source, and write it atomically.
- Define the storage traits that every Rules storage adapter implements, and their shared error. Importers and publishers build on the same base. Scanner adapters have their own traits and are not covered here.
- Host external adapters written in any language, through a JSON-RPC protocol over stdio.
- Provide a conformance kit that every adapter must pass.
- Migrate from one source to another (V1) and read a remote source offline through a snapshot (V2).

**Out of scope**

- Deciding status transitions: the source stores Rules that the domain has already changed.
- Synchronising two sources: there is only one.

## 2. The three roles

The brief replaces "9 interfaces at the same level" with three roles. One tool can play several roles depending on the release.

| Tool                               |        Source        |        Import        | Publishing  |
| ---------------------------------- | :------------------: | :------------------: | :---------: |
| Local JSON file                    |         MVP          | MVP (proposals file) | V1 (export) |
| JSON directory (one file per rule) |          V1          |                      |             |
| CSV                                |                      |          V1          | V1 (export) |
| Jira Cloud / Data Center           |          V2          |          V1          |             |
| Confluence Cloud / Data Center     |                      |                      |     V1      |
| GitHub Issues, GitLab Issues       |                      |          V1          |             |
| Markdown, HTML                     |                      |                      |   V1 / V2   |
| SQL database                       | via external adapter |                      |             |
| External adapter                   |          V1          |          V1          |     V1      |

## 3. Release frame

| Feature                                                   | MVP |  V1 |  V2 |
| --------------------------------------------------------- | :-: | :-: | :-: |
| Storage traits, single-file JSON source                   |  ●  |     |     |
| Canonical, line-oriented, atomic writes                   |  ●  |     |     |
| Published `rulelink-adapter-sdk` contract (native traits) |  ●  |     |     |
| Adapter selection from a list in the application          |  ●  |     |     |
| JSON directory source                                     |     |  ●  |     |
| External adapter protocol 1.0 + proxy                     |     |  ●  |     |
| Conformance kit, reference external adapter in Python     |     |  ●  |     |
| `source migrate` (JSON → directory...)                    |     |  ●  |     |
| `CachedSource` decorator                                  |     |  ●  |     |
| `source info`                                             |     |  ●  |     |
| Remote sources: Jira                                      |     |     |  ●  |
| Offline snapshot `.rulelink/source.lock.json`             |     |     |  ●  |
| Several repositories sharing one source                   |     |     |  ●  |

Postponed:

- **Protection against simultaneous writes** (lock and fingerprint): a later release, not chosen yet. Until then, two writers can silently lose each other's changes: the last write wins.
- **Rule positions in the file** and **change watching**: designed with editor support, as separate traits.

## 4. Technical constraints

- `rulelink-adapter-sdk` depends only on `rulelink-model`, `serde`, `thiserror` and `async-trait` (or explicitly boxed futures: the application uses the traits through `dyn`, which native `async fn` in traits does not support). Its public API is stable within a major version.
- **Canonical writes** for the JSON source: rules in natural order, keys in schema order, 2-space indentation, LF line endings, trailing newline. Formatting is **line-oriented**, so that two people editing different things touch different lines: every object property on its own line, every array element on its own line (never `["a", "b"]` on one line), every `sequences` and `retired` entry on its own line, no alignment padding, no trailing whitespace. Two writes of the same content produce the same bytes. A merge conflict then lands on the few lines that really differ and can be resolved by hand; `rulelink rules format` rewrites the file canonically afterwards, and `check` reports a file that is not canonical.
- **Atomicity**: write to a temporary file in the same directory, `fsync`, then rename.
- **Blocking work**: an `async` method does not stop file access from blocking. If other work must continue meanwhile, the JSON adapter uses asynchronous file access or runs its blocking work separately.
- A remote adapter honours rate limits (`Retry-After` headers), with bounded exponential backoff and configurable timeouts.

## 5. Detailed design

### 5.1 Storage traits — **Adapter** pattern

A storage adapter is split by what it can do. Each tool provides an adapter that translates its storage to these traits. A feature asks only for the traits it needs, and the compiler checks them: code that receives a `RuleReader` cannot write.

```mermaid
classDiagram
    class StorageAdapter {
        <<interface>>
        +create(settings, context) StorageAdapter
    }
    class RuleReader {
        <<interface>>
        +read_ruleset() StoredRuleSet
        +read_rule(id) Option~Rule~
    }
    class RuleWriter {
        <<interface>>
        +init()
        +write_ruleset(rules) WriteOutcome
        +write_rule(rule) WriteOutcome
    }
    class SourceStorage {
        <<interface>>
    }
    class RuleImporter {
        <<interface>>
    }
    class RulePublisher {
        <<interface>>
    }
    StorageAdapter <|-- RuleReader
    StorageAdapter <|-- RuleWriter
    StorageAdapter <|-- RuleImporter
    StorageAdapter <|-- RulePublisher
    RuleReader <|-- SourceStorage
    RuleWriter <|-- SourceStorage
    SourceStorage <|.. JsonAdapter
```

Signatures (proposals; names of supporting types may change with the implementation):

```rust
pub trait StorageAdapter: Send + Sync {
    /// Validates the settings and builds the adapter.
    fn create(settings: RawTable, context: &AdapterContext) -> ConfigResult<Self>
    where
        Self: Sized;
}

#[async_trait]
pub trait RuleReader: StorageAdapter {
    async fn read_ruleset(&self) -> Result<StoredRuleSet, StorageError>;
    async fn read_rule(&self, id: &RuleId) -> Result<Option<Rule>, StorageError>;
}

#[async_trait]
pub trait RuleWriter: StorageAdapter {
    async fn init(&self) -> Result<(), StorageError>;
    async fn write_ruleset(&self, rules: &RuleSet) -> Result<WriteOutcome, StorageError>;
    async fn write_rule(&self, rule: &Rule) -> Result<WriteOutcome, StorageError>;
}

/// What the Source requires.
pub trait SourceStorage: RuleReader + RuleWriter {}

pub enum WriteOutcome { Changed, Unchanged }

pub struct StoredRuleSet {
    pub rules: RuleSet,
    pub canonical: bool,
}
```

These are the only public methods of a storage adapter used as a Source. Callers use nothing specific to one tool.

| Method | Contract |
| --- | --- |
| `create` | Receives the settings **unchecked**, as written, without `kind`. It is the only check of these settings. It returns the adapter with any warnings, or a configuration error listing every problem it found (exit code 2). It does not read or write the storage, and succeeds when the storage does not exist yet. It is synchronous |
| `init` | Creates the storage, empty. If it already exists, returns `AlreadyExists` and leaves it unchanged |
| `read_ruleset` | Returns the whole rule set, and whether it is stored in canonical form (as this adapter would write it). Content of the wrong shape is the `WrongShape` error, which `check` reports as a Finding instead of failing |
| `read_rule` | Returns `None` when the Rule does not exist. A missing or broken storage is still an error. The caller decides what a missing Rule means: for an Identifier the user typed, invalid input (exit code 2). `None` does not make an Identifier free: its number may already have been allocated |
| `write_ruleset` | Replaces the rule set. If there is nothing to change, leaves the storage untouched and returns `Unchanged`. For the JSON source, a change of layout alone is `Changed`. Stored content that cannot be read as a rule set is never replaced: the write returns the error that reading it gives, whether or not the caller read first. A missing storage is created, for the JSON source with its parent directories |
| `write_rule` | Adds the Rule, or replaces the Rule with the same Identifier, and keeps `sequences` up to date. It refuses to put a stored retired Rule back into use as `proposed` or `validated`: retirement is permanent. A Rule is retired if its stored status is `obsolete` or `rejected`. It also fails with `Invalid` on an Identifier that several stored Rules have, as after a bad merge, because the Rule to replace is unknown. These checks live in `rulelink-model`, so every adapter applies the same ones. It cannot tell an intended addition from a replacement: adding an Identifier that is in use replaces that Rule. An Identifier is still never reassigned to a different Rule: the calling code must allocate a new Identifier before saving a new Rule, because `write_rule` alone does not guarantee it. Returns a `WriteOutcome` as `write_ruleset` does |

`AdapterContext` is passed to `create` only, and the adapter keeps what it needs. It carries the project root and the process cancellation signal, whose type is defined in the SDK so that no adapter depends on `app`. The adapter must check the signal itself: passing it does not stop a file operation. The JSON adapter does not check it yet: nothing sets the signal, its file operations are short, and `StorageError` has no category for a cancellation. Both are decided when signal handling is built. Secrets, an HTTP client and logging are added to the context when an adapter needs them; shared services always come from the application, and an adapter never reads the environment directly. Cancelling one request of a long-running process, without the others, is not designed yet.

**Errors.** Apart from the configuration error of `create`, every method returns the same `StorageError`, so the application handles failures without knowing the adapter. Each error carries the storage location, as text for display only, and a message with the details.

| Category | Example with the JSON source | Exit code |
| --- | --- | --- |
| `NotFound` | The rules file does not exist | 3 |
| `Invalid` | The content is broken, or its format is not supported (the message gives the version found and the one expected). For `write_rule`, also content where several Rules have the Identifier being saved | 3 |
| `WrongShape` | The file is JSON but not a rule set. The error also carries the detail and, when known, the line | 3; `check` reports `RL100` instead |
| `ReadFailed` | Permission denied while reading | 3 |
| `WriteFailed` | Disk full while saving, including during `init` | 3 |
| `AlreadyExists` | `init` finds a rules file | 2 during `rulelink init` |
| `Refused` | `write_rule` would put a retired Rule back into use | 2 |

A remote error (exit code 4) and a write conflict (exit code 5) are added when an adapter can report them. Adding a category may require changes in code that uses the SDK.

**`rulelink init`.** There is no method to delete a storage. The application writes `rulelink.toml` first, then calls `init`. If `init` fails, it removes only the `rulelink.toml` it has just written.

**Other features.** `health`, `descriptor`, `capabilities` and `watch_paths` are not part of the storage traits. A separate `Information` trait may later let an adapter report its health and describe itself. Until then, `rulelink doctor` calls `create` then `read_ruleset`, which proves reading only. There is no runtime discovery of the traits an adapter implements: Rust does not provide it, and it is designed when a feature needs it. Change watching is designed later, and must not assume that the storage is a file.

**Importers and publishers** build on `StorageAdapter`, so they are created and report configuration errors in the same way. Their methods are designed when those features are built. They do not have to implement `RuleReader` or `RuleWriter`; whether an export needs all of `RuleWriter` is checked then. The glossary still applies: an import reads **Imported items**, which are never Rules, and a **Publication** is never read back as a Source.

### 5.2 Choosing an adapter

The configuration names a kind (`kind = "json"`). The application owns a plain list from kind to the adapter's `create`, and returns it as a `SourceStorage`, so the compiler checks that each listed adapter reads and writes. An unknown kind is a configuration error that lists the available kinds. `rulelink-config` receives the list from the application and depends on no adapter.

There is no adapter family, registry or configuration schema. A registry can be designed when import, export or external adapters need one.

### 5.3 JSON source — **Adapter**

```mermaid
sequenceDiagram
    autonumber
    participant APP as Command (09)
    participant SRC as JsonAdapter
    participant FS as File system

    APP->>SRC: write_ruleset(rules)
    SRC->>FS: reads rules.json
    SRC->>SRC: canonical serialisation
    alt same content
        SRC-->>APP: Unchanged
    else different
        SRC->>FS: writes a temporary file, fsync, rename
        alt write fails
            SRC-->>APP: StorageError::WriteFailed
        else success
            SRC-->>APP: Changed
        end
    end
```

The rename is atomic, so a failed write leaves the previous file intact. The directory source (`json-dir`, V1) writes several files: it keeps the original content of each file touched (**Memento**) and restores it on failure.

### 5.4 Source decorators — **Decorator** pattern

A decorator wraps an adapter and implements the same storage traits. No decorator is needed to block writes: read-only code receives a `RuleReader`. This does not make the storage itself read-only.

| Decorator        | Used by                      | Effect                                                                                          | Release |
| ---------------- | ---------------------------- | ----------------------------------------------------------------------------------------------- | ------- |
| `TracingSource`  | Always, at `-vv`             | Durations and volumes in logs. Whether to keep it is not decided                                | MVP     |
| `CachedSource`   | LSP (long-running process)   | Reloads only when the storage changes. How it detects a change is designed with change watching | V1      |
| `SnapshotSource` | `check` with a remote source | Reads `.rulelink/source.lock.json`, guarantees offline operation (ADR-008)                      | V2      |

### 5.5 External adapters — **Proxy** pattern

**Problem.** A connector contribution must stay small and must not require Rust (confirmed choice: native + external process).

**Solution.** `ExternalAdapterProxy` implements the adapter traits and relays each call to a child process, using JSON-RPC 2.0 over stdin/stdout (line-delimited messages, logs on stderr). To the application, an external adapter is indistinguishable from a native one: it is a **remote proxy** in the GoF sense.

> **To be redesigned in V1.** The message sequence and the method list below follow the previous contract. The new messages are decided when external adapters are built. They must follow the traits of 5.1, validate settings as part of creation, and return the shared errors.

```mermaid
sequenceDiagram
    autonumber
    participant APP as rulelink
    participant PX as ExternalAdapterProxy
    participant P as rulelink-adapter-notion process

    APP->>PX: importer("notion", cfg)
    PX->>P: starts the declared command
    PX->>P: initialize {protocol: "1.0", rulelink: "0.6.0", config}
    P-->>PX: {protocol: "1.0", name, version, roles: ["import"], problems, warnings}
    APP->>PX: fetch(request)
    PX->>P: import/fetch {query, cursor}
    P-->>PX: {items: [...], next_cursor: "abc"}
    PX->>P: import/fetch {cursor: "abc"}
    P-->>PX: {items: [...], next_cursor: null}
    APP->>PX: drop
    PX->>P: shutdown
    P-->>PX: {}
    PX->>P: exit (then SIGTERM after a delay)
```

**Protocol 1.0 methods**

| Method                      | Parameters                                                                                  | Result                                                   | Role       |
| --------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------------------------- | ---------- |
| `initialize`                | `protocol`, `rulelink_version`, `config`, `workspace_root`, `secrets` (only those declared) | `protocol`, `name`, `version`, `roles`, `problems`, `warnings` (about `config`) | All        |
| `health`                    | —                                                                                           | `{ status: ok\|degraded\|error, details }`               | All        |
| `source/load`               | —                                                                                           | `{ ruleset, fingerprint, positions? }`                   | Source     |
| `source/fingerprint`        | —                                                                                           | `{ fingerprint }`                                        | Source     |
| `source/apply`              | `{ changeset }`                                                                             | `{ fingerprint, summary }` or a `conflict` error         | Source     |
| `import/fetch`              | `{ query, cursor? }`                                                                        | `{ items: [RawItem], next_cursor? }`                     | Import     |
| `publish/preview`           | `{ document, target }`                                                                      | `{ plan }`                                               | Publishing |
| `publish/run`               | `{ document, target, expected_version? }`                                                   | `{ receipt }`                                            | Publishing |
| `shutdown`                  | —                                                                                           | `{}`                                                     | All        |
| `$/log` (notification)      | `{ level, message }`                                                                        | —                                                        | All        |
| `$/progress` (notification) | `{ done, total? }`                                                                          | —                                                        | All        |

Specific JSON-RPC error codes: `-32001` conflict, `-32002` authentication, `-32003` quota, `-32004` target not found, `-32005` unsupported format.

Safeguards:

- Explicit declaration is mandatory; there is never any implicit discovery:
  ```toml
  [adapters.notion]
  command = ["python3", "-m", "rulelink_notion"]
  roles = ["import"]
  secrets = ["NOTION_TOKEN"]
  timeout = "60s"
  ```
- Only the listed secrets are passed on. The process is killed when the timeout expires.
- Messages are validated against the protocol's JSON Schema before they reach the domain.
- The SDK provides minimal helper libraries in Python and TypeScript (V1), plus a template repository.

### 5.6 Conformance kit — **Template Method** pattern

> **To be redesigned in V1.** Several scenarios below rely on removed operations (`health`, `apply`, fingerprints). The same suite must check the contract of 5.1.

`rulelink-adapter-sdk::conformance` provides a test suite with a fixed skeleton. The adapter supplies only the hooks (factory, seed data, cleanup). The same suite runs against a native or an external adapter: `rulelink adapters check <name>`.

| Scenario                                                 | Source | Import | Publishing |
| -------------------------------------------------------- | :----: | :----: | :--------: |
| `initialize` and `health` respond                        |   ●    |   ●    |     ●      |
| Round trip `load` → `apply(empty)` → `load` is identical |   ●    |        |            |
| `apply` with a stale fingerprint → conflict              |   ●    |        |            |
| `extensions` fields preserved                            |   ●    |        |            |
| Pagination until exhaustion, with no duplicates          |        |   ●    |            |
| `preview` has no side effects, `run` is idempotent       |        |        |     ●      |
| Timeout and cancellation honoured                        |   ●    |   ●    |     ●      |

### 5.7 Source migration (V1)

`rulelink source migrate --to json-dir --path rules/` reads the current source with `read_ruleset`, writes the target with the `RuleWriter` methods, checks that both `RuleSet`s are equal, then updates `rulelink.toml`. The command is a **Command** composed of reversible sub-commands: on failure, the target write is undone and the configuration is left untouched.

### 5.8 Remote source and snapshot (V2)

```mermaid
flowchart LR
    pull["rulelink source pull"] -->|"network"| remote["Jira / external adapter"]
    remote --> lock[".rulelink/source.lock.json<br/>versioned in Git"]
    lock --> check["rulelink check<br/>offline"]
    ci["Scheduled CI"] -->|"source pull + PR on change"| lock
```

- `source pull` writes the canonical snapshot and its fingerprint. The snapshot is versioned, so a `check` is reproducible for a given commit.
- `check --fresh` forces a `pull` before the check, for teams that accept the network call.
- Several repositories can share the same remote source. Each repository has its own snapshot (V2).

### 5.9 Remote ([ADR-0009](../adr/0009-a-remote-holds-the-source-levels-and-results.md))

A Remote is not a Storage adapter: it holds the Rules, their numbering, the levels of the Findings and the results, behind the contract in `schemas/remote.openapi.json`. `adapters/remote` speaks it; `rulelink-config` parses `[remote]` instead of `[source]` into `Storage::Remote`.

- **One port.** Use cases reach the Rules and levels through the `Project` trait of `rulelink-app` (`crates/app/src/project/`), and do not know which side holds them. `Workspace::open` picks the implementation: `LocalProject` wraps the `SourceStorage` and the settings of `rulelink.toml`; `RemoteProject` wraps the `Remote` and the state it gave. Both read, save, add, give the levels, the `Destination` of a Recipe and the label output uses. What only one side does has a default: sending a result does nothing locally, and `local_source`, which `init` and `rules format` need, is refused with a Remote. `is_remote` is for wording only.
- **Reading.** `Workspace::open` connects once: discovery, credentials, `GET …/state`. The state is kept in the user's cache folder, outside the repository, unlike the snapshot of 5.8; when the Remote cannot be reached, the cache is used with a warning.
- **Credentials.** Each way to authenticate is a `CredentialProvider` (`adapters/remote/src/auth/`). `auth::providers` lists them in the order they are asked, and `auth::find` takes the first credentials found; its error follows from what the providers answered. To add one, write its type and put it in the list. The process environment is read once, in `connect`, `login` and `logout`, into an `Environment` passed down.
- **Identity of a CI job.** `JobIdentity` comes after `RULELINK_TOKEN`, which someone set on purpose, and before the session. The exchange is the same for every CI; only where the identity token comes from differs (`RULELINK_ID_TOKEN`, or GitHub's own endpoint). A repository controls `remote.url`, so a token is only ever useful where it is sent: GitHub is asked for a token whose audience is that URL, and the audience of `RULELINK_ID_TOKEN`, chosen in the CI file, is read and compared before it is sent. The exchange endpoint must have the origin of `remote.url`.
- **Writing.** The Remote numbers new Rules (`POST …/rules`). A transition or an edit is applied by the model to a copy of the state, and only the Rules `RuleSet::changed_since` returns are sent (`PUT …/rules/{id}`), whole. A Recipe writes through `Destination::Receiver`: the Remote creates the candidates and names the duplicates.
- **Known limits.** A `PUT` carries no revision: an edit made on the Remote after the state was read is overwritten. A change of several Rules is several requests, so a failure halfway leaves the first ones written. Both wait for a revision or a batch endpoint in the contract.
- **Reuse.** The HTTP client, the credentials and the session are private to `adapters/remote` and keyed by Tenant and project. An API Source ([#110](https://github.com/E-Jacques/Rulelink/issues/110)) is a `[source]`, written whole through `SourceStorage`; sharing the client, or a store that numbers Rules itself, needs those pulled out first.

## 6. API and entry points

### 6.1 CLI commands

| Command                          | Options                                    | Effect                                        | Release |
| -------------------------------- | ------------------------------------------ | --------------------------------------------- | ------- |
| `rulelink source info`           | Designed in V1                             | Information about the source of truth         | V1      |
| `rulelink source pull`           | `--check` (fails if the snapshot is stale) | Refreshes the snapshot of a remote source     | V2      |
| `rulelink source migrate`        | `--to <KIND>`, target options, `--dry-run` | Changes the source of truth                   | V1      |
| `rulelink adapters list`         | `--format`                                 | Native and external adapters, roles, versions | V1      |
| `rulelink adapters check <NAME>` | `--role`, `--format`                       | Conformance kit                               | V1      |
| `rulelink adapters new <NAME>`   | `--lang python\|typescript\|rust`          | Generates an adapter skeleton                 | V1      |

### 6.2 `rulelink-adapter-sdk` crate API

| Element                                                                 | Kind                                                   |
| ----------------------------------------------------------------------- | ------------------------------------------------------ |
| `StorageAdapter`, `RuleReader`, `RuleWriter`, `SourceStorage`           | Storage traits                                         |
| `RuleImporter`, `RulePublisher`                                         | Role traits, methods designed later                    |
| `StorageError`, `WriteOutcome`, `RawTable`, `ConfigResult`, `Warning`    | Results                                                |
| `AdapterContext` and its cancellation signal                            | Injected services                                      |
| `RawItem`, `ImportRequest`, `ItemStream`                                | Import types (see 05)                                  |
| `PublicationDocument`, `PublishTarget`, `PublishPlan`, `PublishReceipt` | Publishing types (see 06)                              |
| `protocol::*`                                                           | JSON-RPC messages and schemas of the external protocol |
| `conformance::*`                                                        | Conformance kit                                        |

## 7. Interactions

```mermaid
flowchart LR
    APP["09 Application"] -->|"create, by kind"| SRC["SourceStorage adapter"]
    SRC -->|"RuleSet"| APP
    APP -->|"Rules changed by 01"| SRC
    IMP["05 Import"] --> APP
    PUB["06 Publishing"] --> APP
    LSP["08 LSP"] --> APP
```

## 8. Tests and acceptance criteria

- Writing the same `RuleSet` 1,000 times produces identical bytes.
- Simulated interruption during a write: the original file stays intact.
- Every storage adapter reports the same `StorageError` category for the same failure.
- The reference external adapter passes the conformance kit in CI on Linux, macOS and Windows.

## 9. Open points

Open:

- **`ChangeSet`**: [00](00-global-architecture.md), [01](01-rule-registry.md), [05](05-import.md) and [09](09-project-configuration.md) describe writes and previews as a `ChangeSet` applied by the source. The storage traits have no such method, and what becomes of `ChangeSet` is not decided.
- **Storage location in command output**: for now, commands name `source.path` as the configuration writes it. `rulelink-config` reads it in one place, apart from the adapter's own check. A storage that is not a file will need another answer.

Settled:

- **External protocol transport**: stdio only in 1.0. An HTTP transport could serve hosted adapters, but nothing requires it yet; revisit if a hosted adapter is requested.
- **Database as a source**: Rulelink ships no SQL adapter. A database with a mapping layer is an API, and the external adapter protocol already covers it. A team wraps its database in an external adapter that does the mapping and the writes. If demand appears, a template adapter project containing only the mapping code can be provided (a variant of the reference Python adapter).
