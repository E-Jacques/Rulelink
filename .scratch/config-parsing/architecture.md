# Configuration parsing and output: target architecture

**D1** to **D6** are decided, and the diagrams show them. Designed against `main` at `3519619`, and implemented as described in #66, with these differences from the signatures below:

- `TableParser` also has `section` and `reserved`; `combine` joins two parses.
- `Problem::verbatim` keeps the lines of the TOML parser's report. Every other problem and warning escapes control characters.
- A typo of a missing `version` or `source.kind` is reported with it.
- `property` stops a debug build if the key names another section.

D4 was later revised by the storage adapter design, [02 section 5](../../docs/architecture/02-sources-of-truth.md#5-detailed-design), which this design follows for the Source.

## Goals

1. Each configuration property parses and validates itself.
2. Each adapter parses and validates its own settings: a storage adapter does it in `create`.
3. Parsing returns `ConfigResult<T>`: the value with its warnings (`WithWarnings`), or a `ConfigError`.
4. No library assumes that output goes to stdout.

## What changes

| Today | Target |
| --- | --- |
| `Config::parse` validates every key in one place | Each property is a type with its own `parse` |
| `rulelink-config` validates `source.path` | The JSON adapter's `create` validates it |
| `scan.exclude` is checked in `config`, then its glob syntax at scan time in `scan-fs` | `scan-fs` checks all of it at load time |
| The first problem stops parsing | Independent problems are all collected |
| Unknown keys give a warning (top level, `[rules]`, `[scan]`), an error (`[check]`) or nothing (`[source]`) | Unknown keys are errors everywhere (D3) |
| `app::configuration::warnings` loads the configuration a second time and returns sentences | Warnings come as data from the one parse |
| `Bootstrap`, in the `app` library, calls `eprintln!` | Only a surface (CLI, later LSP) writes output |

## 1. Who owns what

```mermaid
flowchart TB
    subgraph surfaces["Surfaces: the only code that writes output"]
        CLI["rulelink-cli<br/>Presenter on stdout and stderr"]
        LSP["rulelink-lsp (V1)<br/>editor diagnostics"]
    end

    APP["rulelink-app<br/>Workspace, owns the adapter list"]
    CFG["rulelink-config<br/>reads TOML, owns version,<br/>source.kind, rules.prefix<br/>and check.levels"]
    CHECK["rulelink-check<br/>Code, Level, Levels"]
    JSON["adapter-json<br/>owns the rest of [source]: path"]
    SCAN["adapter-scan-fs<br/>owns [scan]: exclude"]
    SDK["rulelink-adapter-sdk<br/>parsing and storage contracts, ProjectPath"]
    MODEL["rulelink-model<br/>IdPrefix"]

    CLI --> APP
    LSP --> APP
    APP --> CFG
    APP --> JSON
    APP --> SCAN
    CFG --> SDK
    JSON --> SDK
    SCAN --> SDK
    SDK --> MODEL
    CFG --> MODEL
    CFG --> CHECK
```

- `rulelink-config` never depends on an adapter. `app` passes it the list from each Source kind to that adapter's `create`.
- New edges: `config → adapter-sdk`, `app → adapter-sdk`, `scan-fs → adapter-sdk`. `json → adapter-sdk` already exists.
- The contract lives in `adapter-sdk` because adapter authors must implement it.
- `ProjectPath` (relative, no `..`) moves to the SDK so that later path-based adapters reuse it. Like today's check, it does not follow symbolic links.
- The SDK has its own `RawValue`, so `toml` is not part of its public interface. `config` converts TOML into it. The SDK's allowed dependencies are those of 02 section 4.

## 2. The parsing contract

A **storage adapter** has one entry point for its settings, `StorageAdapter::create(settings, context) -> ConfigResult<Self>`: it validates them and builds the adapter (02 section 5.1). Its `ConfigError` is the configuration error. Inside `create`, it may use `TableParser` and `Property` to get the behaviour below. `AdapterConfig` is not part of the storage contract; scanner adapters, which have their own traits, keep it as designed here.

```mermaid
classDiagram
    direction LR

    class Property {
        <<trait>>
        +KEY : str
        +parse(raw Option~RawValue~) ConfigResult~Self~
    }
    class AdapterConfig {
        <<trait>>
        +kind() str
        +parse(table RawTable) ConfigResult~ConfigMap~
    }
    class TableParser {
        +new(table RawTable) TableParser
        +property~P~() TableParser
        +finish() ConfigResult~ConfigMap~
    }
    class WithWarnings~T~ {
        +value T
        +warnings Vec~Warning~
    }
    class ConfigError {
        +problems NonEmpty~Problem~
    }
    class ConfigMap {
        +get~P~() Result~P~
        +merge(other ConfigMap)
    }
    class Warning {
        +key KeyPath
        +message String
    }
    class Problem {
        +key KeyPath
        +message String
    }

    AdapterConfig ..> TableParser : uses
    TableParser ..> Property : calls each
    TableParser ..> WithWarnings : Ok
    TableParser ..> ConfigError : Err
    WithWarnings o-- ConfigMap : T for a table
    WithWarnings o-- Warning
    ConfigError o-- Problem
```

```rust
pub type ConfigResult<T> = Result<WithWarnings<T>, ConfigError>;
```

A property returns `ConfigResult<Self>`. A table and the whole file return `ConfigResult<ConfigMap>`; a storage adapter's `create` returns `ConfigResult<Self>`. Loading the whole file also keeps the Source adapter that `create` built, beside the map:

```rust
pub struct Loaded {
    pub configuration: ConfigMap,
    pub source: Box<dyn SourceStorage>,
    /// `source.path` as written, only for output that names the rules file.
    pub source_path: Option<ProjectPath>,
}
// load(..) -> ConfigResult<Loaded>
```

**A property** decides everything about itself: whether it is required, its default, its type, normalisation, validation and its warnings. It receives `None` when the key is absent.

**`TableParser`** is where the shared behaviour sits, so no property or adapter repeats it:

- it runs every declared property, even after one fails;
- it collects problems and warnings;
- it reports a problem for each key that no property claimed;
- it returns a map only if there is no problem.

### What the parser guarantees

An `Ok` result means the data respects every rule below, so no reader checks it again.

| Guarantee | How it is enforced |
| --- | --- |
| Every declared property is in the map, an absent optional one with its default | `finish` returns a map only when each declared property parsed |
| Each value is valid | A property type has private fields, and parsing is the only way to build it from configuration |
| `get::<P>()` returns a `P`, never another type | Each entry is stored under its Rust type, by `TableParser` only |
| Nobody can add or replace a value | `ConfigMap` has no public insert or constructor. `merge` only joins parsed maps |

```rust
impl ConfigMap {
    /// Fails only if `P` was never declared to the parser: a bug, not a user mistake.
    pub fn get<P: Property>(&self) -> Result<&P, UndeclaredProperty>;
}
```

The compiler cannot prove that a property was declared, so `get` still returns a `Result`. The workspace denies `unwrap`, and `app` converts `UndeclaredProperty` to an internal error (exit code 10). A test for each owner of properties in the map reads every one of them from a parsed map, which catches a forgotten declaration before release. These guarantees cover the map; the settings of a storage adapter stay inside the adapter.

### Properties and owners

```mermaid
classDiagram
    direction TB
    class Property {
        <<trait>>
    }
    namespace config {
        class Version
        class SourceKind
        class RulesPrefix
        class CheckLevels
    }
    namespace adapter_json {
        class SourcePath
    }
    namespace adapter_scan_fs {
        class ScanExclude
    }
    Property <|.. Version
    Property <|.. SourceKind
    Property <|.. RulesPrefix
    Property <|.. CheckLevels
    Property <|.. SourcePath
    Property <|.. ScanExclude
```

| Property | Required | Validates |
| --- | --- | --- |
| `version` | yes | equals `1` |
| `source.kind` | yes | non-empty text |
| `rules.prefix` | yes | `IdPrefix::parse`, which stays in `model` |
| `check.levels` | no, none set by default | each name is a Finding code, each value is `error`, `warning` or `off` |
| `source.path` | yes | `ProjectPath`, parsed inside the JSON adapter's `create`; not in the map |
| `scan.exclude` | no, empty by default | trimmed, not blank, no leading `!`, valid glob |

Whether a kind exists is the one check `source.kind` cannot make alone: the application's adapter list makes it, and its error lists the available kinds.

## 3. Parsing flow

```mermaid
flowchart TD
    T["rulelink.toml text"] --> S{"TOML syntax valid?"}
    S -- no --> STOP["Err: stop"]
    S -- yes --> V{"version supported?"}
    V -- no --> STOP
    V -- yes --> K["parse source.kind"]
    V -- yes --> R["parse rules"]
    V -- yes --> SC["scan-fs parses scan"]
    V -- yes --> CK["parse check"]

    K --> KQ{"kind in the list?"}
    KQ -- yes --> SA["that adapter's create receives<br/>the rest of source"]
    KQ -- no --> KP["add a problem<br/>other source keys stay unchecked"]

    SA --> M["gather each parse result"]
    KP --> M
    R --> M
    SC --> M
    CK --> M

    M --> Q{"any problem?"}
    Q -- yes --> E["Err ConfigError<br/>problems only, warnings dropped"]
    Q -- no --> O["Ok WithWarnings<br/>configuration, Source adapter + warnings"]
```

Only two failures stop at once: invalid TOML and an unsupported version, because nothing after them can be trusted. A top-level key or section that nobody owns is a problem too. As documented in 09 §3, its message suggests the closest known key, and `x-*` keys and the content of `[adapters.*]` are accepted without a message.

## 4. One command run

```mermaid
sequenceDiagram
    autonumber
    participant CLI as CLI command
    participant WS as app Workspace
    participant CFG as config
    participant AD as adapters
    participant OUT as CLI Presenter

    CLI->>WS: open(root)
    WS->>CFG: load(root, adapter list)
    CFG->>AD: create(source settings, context), or parse(own table) for the scanner
    AD-->>CFG: ConfigResult of the adapter, or of a ConfigMap
    CFG-->>WS: ConfigResult of Loaded
    alt configuration refused
        WS-->>CLI: Err with problems
        CLI->>OUT: error(failure)
    else configuration accepted
        WS-->>CLI: Workspace WithWarnings
        CLI->>OUT: warn(each warning)
        CLI->>WS: run the use case on the Workspace
        WS-->>CLI: typed result or app Error
        CLI->>OUT: log(result) or error(failure)
    end
```

`Workspace::open` is the only way to get a `Workspace`, and every use case that needs configuration takes one, so the order cannot be wrong. The surface receives the warnings before the use case runs, so a later failure (a missing Source, for example) cannot lose them, and use case results need no warning field. `init` takes no `Workspace`, because there is no configuration yet. It writes `rulelink.toml`, gets the Source adapter through `create`, then calls its `init`; if that fails, it removes only the `rulelink.toml` it has just written. This replaces `app::configuration::warnings` and the CLI's `warn_about_configuration`.

`app` reads no storage setting, and the scanner receives nothing from the storage adapter. The scan therefore no longer skips the rules file on its own: an Annotation quoted in the text of a Rule counts, unless the file is listed in `.rulelinkignore`. This case is unlikely, and the user handles it. How a command that succeeds names the storage is not decided (02 section 9): today `check` and `rules format` print the Source path.

## 5. Output

```mermaid
flowchart LR
    LIB["Libraries<br/>model, config, adapters, app"] -- "return values:<br/>results, warnings, errors" --> S{"surface"}
    LIB -. "tracing events<br/>(debug logs)" .-> SUB["subscriber installed<br/>by the process"]

    S --> H["CLI text<br/>results: stdout<br/>warnings, errors: stderr"]
    S --> J["CLI JSON (#16)"]
    S --> L["LSP (V1)<br/>diagnostics, stdout is protocol only"]
```

- **User-facing output is returned data.** The app has no `Printer` or `Logger` trait: the surfaces differ in what they do with the data, so returning it is enough.
- **Debug logs use `tracing`**, as already documented (00 §9.4). They never carry something the user must see.
- **CLI `Presenter`** offers `log`, `warn` and `error`, so a command says what kind of message it has and only the presenter knows where it goes. It receives its two writers (`impl Write`), so tests read what it wrote without starting a process.
- **`Bootstrap`** stops printing: `Entrypoint` gains a `report_failure(error)` hook that each surface implements.

## Behaviour changes to expect

- Every command that opens a Workspace now refuses an invalid `scan.exclude` glob. Today only a scanning command does. The class stays configuration error, exit code 2.
- One run can report several configuration problems.
- A file with an unknown key that only warns today, or is ignored under `[source]`, is refused (configuration error, exit code 2).
- No property produces a warning yet. `WithWarnings.warnings` is there for the first one, such as a deprecated key.
- `rulelink init` keeps its template. The test that loads it back moves to `app`, where the adapters are known.
- The scan no longer skips the rules file. To change with the implementation: "Which files are scanned" in `docs/public/concepts/specify-rules-in-code.md`, which must also explain the `.rulelinkignore` entry.
- A failed write of the Rules exits with code 3 instead of 10. To change with the implementation: the exit codes in the public CLI pages and the CI guide.

## Not in this design

- An adapter family or registry. The application's list from kind to `create` is enough (02 section 5.2).
- Layered configuration (09 §5.1). Layers could merge into one raw table before parsing; provenance would need more work.
- Line and column in `Problem` and `Warning`. An editor surface will want them, and `RawValue` would have to carry them. TOML syntax errors keep the parser's full message, with its line, as today.

## Dependent tickets

| Ticket | Reuses | Still missing |
| --- | --- | --- |
| #60 `doctor` | all problems from one parse, or all warnings when it succeeds | Source checks, with `read_ruleset` on the adapter that `create` built. If only another section fails, `doctor` needs that adapter from a failed parse, which `ConfigError` does not give for now (see D6) |
| #63 property reference | one owner per property, one page section per owner | the public pages |
| #16 `check --format json` | warnings as data | whether the report schema includes them |

## Decisions

### D1. What is the `Map`? Decided: a typed map

`map.get::<RulesPrefix>()` returns a checked `RulesPrefix`. The parser must ensure that the data is respected: see [What the parser guarantees](#what-the-parser-guarantees).

Rejected: a text map (`map["source.path"]`), where every reader converts the value again, and one struct per owner, which is not a map.

### D2. Do warnings survive a failed parse? Decided: no

`ConfigError` holds problems only, and warnings come only with an `Ok` result. This keeps the code simpler.

Accepted cost: a warning that would explain a problem appears only once the problem is fixed.

### D3. What does an unknown key do? Decided: it is an error, everywhere

`x-*` names and the content of `[adapters.*]` stay accepted without a message. As 09 §3 targets, the error suggests the closest known key, which is new work.

This reverses part of what #62 shipped. It was confirmed with today's behaviour in view:

| Where | Today |
| --- | --- |
| Top level, `[rules]`, `[scan]` | warning, the key is ignored |
| `[check]` | configuration error |
| `[source]` | ignored without a warning |

To change with the implementation: the note in 09 §3 about the MVP behaviour, the public page `docs/public/concepts/configuration.md`, and `crates/config/src/unknown.rs` with its tests.

Rejected: keeping today's levels and adding a warning in `[source]`.

### D4. How does an adapter describe its settings? Decided: its own code is the validation

An adapter has no `config_schema()`. `doctor` goes through the same code as every other command, so they cannot disagree. A schema may be added later for editor completion only.

**Revised:** for a storage adapter, that code is `create`, which receives the unchecked settings and returns the adapter with its warnings, or every problem it found. There is no separate public `parse`.

02 and 09 §3 record this. The external adapter protocol is redesigned in V1, and must validate settings as part of creation (02 section 5.5).

Rejected: a schema next to the validation, two rule sets that can disagree; and a typed configuration checked first and then passed to `create`, a second public method for each adapter.

### D5. Who owns `[scan]`? Decided: `scan-fs`, the whole section

`scan.exclude` validates itself completely, next to the library that reads the patterns.

09 §4 also plans `scan.tag` and `scan.kinds`. Their owner is chosen when they are added: one that is needed without walking files (the marker, for an editor reading an unsaved file) moves to shared code and stays under `[scan]` in the file.

Rejected: `config` owning the section with `scan-fs` checking the globs, validation in two places.

### D6. What does `doctor` get when parsing fails? Decided: problems only, for now

`doctor` skips the Source checks when the configuration is invalid, even if `[source]` is fine. #60 accepts that an invalid configuration "may hide" the Source.

Planned later: more rules will be added so that `ConfigError` also carries the values that did parse (the rejected option for now). They are not defined yet, and will have to say how this fits the parser's guarantees, since such a map is incomplete.
