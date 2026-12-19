# Plan 01: the Remote (#109)

Design: ADR-0009 (PR #111, this branch is stacked on it). Contract: `schemas/remote.openapi.json`, explained in `docs/public/remote/`.

## Layers

```text
rulelink.toml ──config──▶ Loaded { storage: Local{source, path} | Remote(RemoteSettings) }
                               │
app::Workspace::open (async) ──┤ Local: as today
                               └ Remote: rulelink-adapter-remote::Remote::connect
                                    discovery → credentials → GET state
                                    (network failure → cache + notice; none → exit 4)
                                    → Snapshot { rules: RuleSet, levels: Levels }
use cases ── read: snapshot ── add: POST /rules ── transitions/edit: model change, then PUT /rules/{id}
recipes ── Destination::Source{storage, prefix} | Destination::Remote(dyn CandidateReceiver)
check ── after the report: POST /results (failure → notice, exit code unchanged)
cli ── login / logout, --verbose (credentials notice)
```

## One sentence

`Remote::connect` gives the state of one project of a Remote, read from it or, when it cannot be reached, from the cache.

## Interface

```rust
// adapters/remote (new crate rulelink-adapter-remote)
pub struct RemoteSettings { url: RemoteUrl, tenant: Name, project: Name }   // StorageAdapter-like parse of [remote]
pub struct Remote;          // connected client: credentials resolved, discovery read
impl Remote {
    pub async fn connect(settings: &RemoteSettings, env: &Environment) -> Result<Connected, RemoteError>;
    pub async fn create_rule(&self, draft: &RuleDraft) -> Result<Rule, RemoteError>;
    pub async fn replace_rule(&self, rule: &Rule) -> Result<Rule, RemoteError>;
    pub async fn send_result(&self, result: &CheckResult) -> Result<(), RemoteError>;
}
impl CandidateReceiver for Remote { … }             // adapter-sdk capability
pub struct Connected { remote: Remote, snapshot: Snapshot, notices: Vec<Notice> }
pub async fn login(settings, Flow) / pub fn logout(settings)
```

`adapter-sdk` gains `Destination` (in `RecipeContext`, replacing `source` + `id_prefix`) and `CandidateReceiver`. **BREAKING CHANGE** for Recipe authors.

## Misuse

- Reading the state before authenticating, or using a half-read state: impossible, `connect` returns a `Connected` with its snapshot or fails.
- Sending `RULELINK_TOKEN` elsewhere: the token is bound to the `RemoteSettings` URL inside `Remote`; no request takes a URL from outside (the OIDC issuer gets no Remote token).
- A write that leaves the cache stale: `create_rule`/`replace_rule` refresh the cache themselves.
- A Recipe numbering Rules locally with a Remote: `Destination::Remote` carries no prefix.

## Ownership

- `[remote]` parsing and its types: the remote adapter (it owns its settings, as `[source]` adapters do). Conflicts with `[source]`, `rules.prefix`, `[check.levels]`: `rulelink-config`.
- Levels parsing (names, values, fixed levels): `rulelink-check` (`Levels::set`, `Code::from_str`), reused by config and the remote adapter.
- Duplicate detection with a Remote: the Remote. Locally: `rulelink-import`.
- Commit SHA and uncommitted flag: `rulelink-adapter-git` (runs `git`); the scanned files: `LinkIndex::files`.
- Error class: every Remote failure is `app::Error::Remote` (exit 4); the message is built by the adapter, which knows the operation, the URL and the next step.

## Smells checked

- Temporal coupling: `Workspace::open` connects and reads once; nothing else must be called first.
- Primitive obsession: `RemoteUrl`, `Name`, `Token` (Debug hides it), not `String`.
- Catch-all error: `RemoteError` splits Unreachable / NoState / Unauthenticated / Refused / NotImplemented / Unsupported / Invalid; `app` matches every variant.
- Display text in the core: Remote messages live in the adapter, CLI wording (verbose line) in the CLI.

## DRY

Looked for: HTTP client with error body parsing (`external-services::jira_api::http`): Jira-specific auth and retries, so the Remote client is its own small module; rules file parsing (reused by moving the JSON adapter's `shape::parse` behind a public `parse_rules`); levels parsing (reused from `rulelink-check`); atomic file writes (JSON adapter has `replace_file`; the remote cache needs the same, kept local, 15 lines, noted).

## Dependent tickets

| Ticket | Reuses | Missing |
| ------ | ------ | ------- |
| #110 API Source | the Source part of the contract (state/rules endpoints), the HTTP client and error format of the adapter | a `[source] kind = "api"` entry; levels and results stay Remote-only |

## input-boundaries

| input | check | error | test |
| ----- | ----- | ----- | ---- |
| `remote.url` | https, or http on loopback; host; no query/fragment | config error naming the key (2) | e2e |
| `remote.tenant`, `remote.project` | `[A-Za-z0-9._-]{1,64}` | config error (2) | e2e |
| `[source]`/`rules.prefix`/`[check.levels]` with `[remote]` | refused | config error naming the setting (2) | e2e |
| discovery document | `contract` = 1, unknown keys ignored | exit 4 naming the Remote | e2e |
| state: rules | rules file format, strict | exit 4 | e2e |
| state: levels | known Finding + known level + not fixed; unknown Finding warned | exit 4 / warning | e2e |
| candidate results | one per candidate, `created` xor `duplicate_of` | exit 4 | e2e |
| `RULELINK_TOKEN` | non-empty after trim; sent only to `remote.url` | — | e2e |
| `RULELINK_SESSION_STORE` | `keychain` or `file` | config error naming the variable (2) | unit |
| SSH answer | JSON `{token}` non-empty | treated as no credentials | e2e |
| cache file | parsed like the state; broken → treated as absent | exit 4 if needed | unit |
| OIDC answers | required fields present | exit 4 | e2e (device) |
