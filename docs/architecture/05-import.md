# 05 — Rule import

> Import feeds the Source: it creates `proposed` Rules, which a human then validates. It is the "Jira feeds" step of the real-world flow, and the entry point for retro-documentation. From V1 every import is a Recipe ([11](11-recipes.md), [ADR-0008](../adr/0008-recipes-are-step-sequences-driven-by-the-core.md)); this document describes the import logic Rulelink gives Recipes, the Proposals file and the Jira client they use.
> Crates: `rulelink-import` (extraction, mapping, reconciliation, Proposals file), `rulelink-external-services` (module `jira_api`), the crates of the built-in import Recipes.
> See also: [01 Registry](01-rule-registry.md), [02 Sources](02-sources-of-truth.md), [07 Agents](07-agent-integration.md), [11 Recipes](11-recipes.md).

## 1. Role and scope

**Responsibilities**

- Give import Recipes the logic to extract candidate Rules from raw items (configurable regex, field mapping, passthrough).
- Reconcile candidates with existing Rules: new Rule, duplicate, update of a proposal, conflict.
- Allocate the Identifiers of new Rules.
- Define and parse the Proposals file.
- Read Jira Cloud and Data Center, in `rulelink-external-services` (`jira_api`).

**Invariants of the import logic**

These hold for every Recipe that imports with this logic. A Recipe that writes the Source by other means is not bound by them (ADR-0008).

- It only creates `proposed` Rules. In the MVP it never modifies an existing Rule. From V1, it never modifies a `validated` or `obsolete` Rule, except when the Recipe asks for it (the planned `--update-validated`), which reverts them to `proposed`.
- It never writes back to the originating tool.
- The origin is always filled in (`origin.kind`, `origin.ref`, `origin.url`). A Proposals file item without one gets `{"kind": "import"}`.

## 2. Release frame

| Feature                                                                                                           | MVP | V1  | V2  |
| ----------------------------------------------------------------------------------------------------------------- | :-: | :-: | :-: |
| Import of a JSON proposals file (format in section 4.8): `import file` in the MVP, the `file-import` Recipe in V1 |  ●  |  ●  |     |
| Preview (`--dry-run`) of `import file`; Recipes have no preview in V1 (11)                                        |  ●  |     |     |
| Duplicates skipped by statement (case, accents and spaces ignored)                                                |  ●  |     |     |
| Candidates whose statement is that of a `rejected` rule: skipped like any duplicate, with no flag to override     |  ●  |     |     |
| Jira Cloud (REST v3, ADF) and Data Center (REST v2, wiki markup) import, as built-in Recipes                      |     |  ●  |     |
| Configurable regex extraction, several rules per issue                                                            |     |  ●  |     |
| Mapping of Jira fields to application, module, labels                                                             |     |  ●  |     |
| CSV import with column mapping, as a built-in Recipe                                                              |     |  ●  |     |
| GitHub Issues and GitLab Issues import, as built-in Recipes                                                       |     |  ●  |     |
| Incremental cursor (where a Recipe keeps it is open, 11)                                                          |     |  ●  |     |
| Import through a Recipe written with an SDK (11)                                                                  |     |  ●  |     |
| Scheduled CI import that opens a PR                                                                               |     |     |  ●  |
| Import from a specification through the generation skill (07)                                                     |     |     |  ●  |

## 3. Technical constraints

- Network adapters are asynchronous (`tokio`, `reqwest` with rustls). The pipeline is a stream (`Stream`): 10,000 issues are never all in memory at once.
- Pagination, rate limits (`429`, `Retry-After`), bounded exponential backoff and per-request timeouts are configurable per adapter.
- Authentication without secrets in the configuration:
  - Jira Cloud: email + API token with basic authentication, or OAuth 2.0 (3LO) in V2.
  - Jira Data Center: Personal Access Token as `Bearer`.
  - GitHub: `GITHUB_TOKEN` or `gh auth token`. GitLab: `GITLAB_TOKEN` or `CI_JOB_TOKEN`.
- Imported text is **data**. It is stored as is in `statement`, after conversion to plain text, and Rulelink never interprets it as an instruction. Skills also present it as data (07).

## 4. Detailed design

### 4.1 Import logic offered to Recipes

There is no import pipeline with a fixed skeleton: each import is a Recipe (11) that reads the outside service with its own code, then writes into the Source the core gives it. To import like `import file` does, a Recipe chains the parts below, each usable on its own.

```mermaid
flowchart LR
    A["read items<br/>Recipe's own code, jira_api"] --> B["extract<br/>Strategy, 4.2"]
    B --> C["map<br/>FieldMapper, 4.5"]
    C --> D["reconcile<br/>MergePolicy, 4.6"]
    D --> E["allocate Identifiers"]
    E --> F["write<br/>Source"]
```

```mermaid
classDiagram
    class Extractor {
        <<interface>>
        +extract(item) Vec~Candidate~
    }
    class FieldMapper {
        +map(candidate, item) RuleDraft
    }
    class MergePolicy {
        <<interface>>
        +decide(draft, existing) Decision
    }
```

- The import logic allocates Identifiers. A Recipe may give its own instead; Rulelink imposes nothing on it.
- Recipes have no preview in V1: a Recipe that wants the person to confirm asks a yes/no Question.
- How writes are grouped is open (02, section 9): `ChangeSet` is not decided.

### 4.2 Extraction — **Strategy**

| Strategy               | Input                              | Output                     | Use                                                    |
| ---------------------- | ---------------------------------- | -------------------------- | ------------------------------------------------------ |
| `RegexExtractor`       | Issue text converted to plain text | 0 to n candidates per item | Jira, issues: "RULE XXXX_N : my business rule" pattern |
| `FieldExtractor`       | Structured fields                  | 1 candidate per item       | CSV, a custom Jira "Business rule" field               |
| `PassthroughExtractor` | Drafts already in Rulelink format  | 1 candidate per draft      | Proposals file (retro-documentation, skills)           |

Default pattern of V1, a flat `pattern` setting of each Jira Recipe (`[recipe.jira-import]`), with named groups:

```toml
[recipe.jira-import]
pattern = '(?m)^[ \t]*RULE[ \t]+(?P<code>[A-Za-z0-9_-]+)[ \t]*:[ \t]*(?P<title>.+?)[ \t]*$'
```

Recognised groups: `title` (required), `statement` (else the title is the statement) and `module`. Other groups, such as `code`, are allowed and unused: Rulelink allocates the Identifiers, so there is no `id_template`. Spaces inside a line are `[ \t]`, never `\s`, so that a match never runs on to the next line. An issue can contain several rules: each match yields a candidate, and all of them share the issue as origin (`kind = "jira"`, `ref` = the issue key, `url`).

Set aside for later: a `strategy` key choosing among the strategies above, and a `statement = "following-paragraph"` mode.

### 4.3 Jira Cloud and Data Center — **Bridge**

> From V1 this client lives in the `rulelink-external-services` crate, module `jira_api`, which depends on no Rulelink crate (11, section 4.5). It is used by the Jira Recipes, and by the Jira Source in V2. `JiraImporter` below becomes the code of the Jira Recipes.

**Problem.** Two editions, two APIs (confirmed choice: both). The differences lie in authentication, endpoints, pagination and text format. The use case ("fetch issues by JQL") is the same.

```mermaid
classDiagram
    class JiraImporter {
        -api: JiraApi
        -fields: FieldMapping
        +fetch(ctx, request) ItemStream
    }
    class JiraApi {
        <<interface>>
        +search(jql, fields, page) Page~RawIssue~
        +issue_url(key) Url
        +to_text(raw_description) String
    }
    class JiraCloudApi {
        -base: Url
        -auth: BasicToken or OAuth
        +search() POST /rest/api/3/search/jql
        +to_text() ADF to text
    }
    class JiraDataCenterApi {
        -base: Url
        -auth: BearerPat
        +search() GET /rest/api/2/search
        +to_text() wiki markup to text
    }
    class JiraFamily {
        +create_importer(cfg)
        +create_source(cfg) V2
    }
    JiraImporter --> JiraApi : bridge
    JiraApi <|.. JiraCloudApi
    JiraApi <|.. JiraDataCenterApi
    JiraFamily ..> JiraImporter
```

| Aspect         | Cloud                                                               | Data Center                                               |
| -------------- | ------------------------------------------------------------------- | --------------------------------------------------------- |
| Detection      | `edition = "auto"`: `GET /rest/api/2/serverInfo` → `deploymentType` | Same                                                      |
| Search         | v3 JQL search endpoint, `nextPageToken` pagination                  | `/rest/api/2/search`, `startAt` / `maxResults` pagination |
| Description    | Atlassian Document Format (JSON)                                    | Wiki markup (text)                                        |
| Authentication | Email + API token (basic)                                           | PAT (`Bearer`)                                            |
| Link           | `https://<site>.atlassian.net/browse/<KEY>`                         | `<base>/browse/<KEY>`                                     |

Exact endpoints are verified by `wiremock` tests on recorded responses. The adapter documentation states the minimum supported Data Center version.

### 4.4 ADF conversion — **Visitor**

ADF is a tree of nodes (`paragraph`, `bulletList`, `heading`, `table`, `mention`, `inlineCard`...). A **Visitor** produces the plain text used by extraction: one line break per paragraph and per list item, so the line-by-line pattern works. An unknown node is visited through its children, then ignored: a new node type on the Atlassian side does not break the import.

```mermaid
classDiagram
    class AdfVisitor {
        <<interface>>
        +visit_doc(n)
        +visit_paragraph(n)
        +visit_heading(n)
        +visit_list_item(n)
        +visit_text(n)
        +visit_unknown(n)
    }
    class PlainTextVisitor {
        -out: String
    }
    AdfVisitor <|.. PlainTextVisitor
```

Data Center wiki markup goes through a simpler line-by-line converter (`WikiToText`), which strips `{code}`, `*bold*`, `h1.` markers and keeps the text.

### 4.5 Field mapping — **Adapter**

```toml
[recipe.jira-import.fields]
application = "project.name"                 # path within the issue
module      = "components[0].name"
labels      = "labels"
scope.covered  = "customfield_10231"         # custom field, if the team has one
```

`FieldMapper` translates a `RawItem` (generic JSON) into a `RuleDraft`, using simple field paths. Explicit values captured by the regex (`module`) take precedence over the mapping.

### 4.6 Reconciliation — merge **Strategy**

> **MVP.** Reconciliation is by statement only: a candidate whose statement is that of any rule of the Source (`rejected` included) or of an earlier candidate is skipped and reported. Statements compare ignoring case, accents and whitespace runs (`StatementKey` in `rulelink-model`). There is no identifier match, no title similarity, no `--merge` policy and no confirmation. The design below is V1.

```mermaid
flowchart TD
    D["Draft"] --> Q1{"identifier already present?"}
    Q1 -->|"no"| Q2{"title very close to an existing rule?<br/>(normalised Jaro-Winkler ≥ 0.92)"}
    Q2 -->|"no"| ADD["Addition, status proposed"]
    Q2 -->|"yes"| DUP["Likely duplicate: reported, not added<br/>unless --allow-similar"]
    Q1 -->|"yes"| Q3{"existing status"}
    Q3 -->|"proposed"| Q4{"different content?"}
    Q4 -->|"no"| SKIP["Unchanged"]
    Q4 -->|"yes"| UPD["Update according to the policy"]
    Q3 -->|"validated"| CONF["Conflict: reported<br/>--update-validated reverts it to proposed"]
    Q3 -->|"obsolete"| OBS["Ignored, reported"]
    Q3 -->|"rejected"| RET["Ignored, reported"]
```

| Policy (`--merge`) | Existing proposed rule, different content                          |
| ------------------ | ------------------------------------------------------------------ |
| `skip` (default)   | Keeps the existing rule, reports the difference                    |
| `update`           | Replaces imported fields, keeps local fields (`labels`, `related`) |
| `replace`          | Replaces the whole rule                                            |

### 4.7 Running an import

An import runs as `rulelink recipe exec <id>` (11). The run goes through the bus (09), and therefore through its middleware: source lock and logging. Cancelling stops the Recipe between two Steps; what it wrote in earlier Steps stays written.

### 4.8 Proposals file format (MVP)

This is the format produced by the retro-documentation skill and read by `import file` (MVP), then by the `file-import` Recipe (V1). The public description is `docs/public/concepts/proposals-file.md`.

```json
{
  "$schema": "https://example.com/any-schema.json",
  "proposals": [
    {
      "title": "Discount capped at 30% of the pre-tax total",
      "statement": "The cumulative discount on an order cannot exceed 30% of the total excluding tax.",
      "module": "Discounts",
      "applications": ["shop"],
      "scope": { "covered": ["B2B orders"], "excluded": ["Staff orders"] },
      "origin": { "kind": "retrodoc", "ref": "src/orders/discount.py:58" }
    }
  ]
}
```

- `title` and `statement` are required; values are checked as by `rules add` (trimmed, not blank, no duplicates in a list, title at most 120 characters, no control character but `\n` and `\t`, `\r\n` stored as `\n`).
- `id` and `status` are accepted with any value and ignored: the registry allocates the identifier (01) and the rule is `proposed`.
- A top-level `$schema` is accepted and ignored. Any other key, at any level, is refused, `evidence` and `confidence` included: the evidence of a retro-documented rule stays in the conversation or the agent's notes (#22).
- One invalid item refuses the whole file; every invalid item is reported. The file is at most 2 MiB, UTF-8 without a byte order mark.
- Each item, `scope` and `origin` is parsed from its own raw JSON text after checking that it is an object: serde would read a struct from an array by position, and `serde_json::Value` keeps only the last of two duplicate keys.
- In the MVP, `rulelink-app` reads the file, `rulelink-import` parses it (`Proposals::parse`) and reconciles it (`import`). In V1 the `file-import` Recipe does the same.

## 5. API and entry points

### 5.1 CLI commands

| Command                                                 | Release            |
| ------------------------------------------------------- | ------------------ |
| `rulelink import file <FILE> [--dry-run]`               | MVP, removed in V1 |
| `rulelink recipe exec file-import --answer path=<FILE>` | V1                 |
| `rulelink recipe exec jira-import --answer jql=<JQL>`   | V1                 |
| `rulelink recipe exec jira-ticket-import`               | V1                 |
| `rulelink recipe exec csv-import --answer path=<FILE>`  | V1                 |
| `rulelink recipe exec github-import`, `gitlab-import`   | V1                 |

The `import jira`, `import csv`, `import github`, `import gitlab` and `import <external>` commands planned before are not built (ADR-0008). Their options (`--project`, `--since`, `--edition`, `--pattern`, `--map`, `--delimiter`, `--label`, `--state`) and the planned common ones (`--merge`, `--allow-similar`, `--update-validated`, `--limit`) become settings or Questions of each Recipe, decided per Recipe.

Example summary of a Jira Recipe, which may ask a yes/no Question before writing:

```
jira-import · project = FAC AND updated >= -7d · 23 issues read

  + RULE-FACT_12  Prorated subscription on cancellation                FAC-1402
  + RULE-FACT_13  No proration within 7 days                           FAC-1402
  ~ RULE-FACT_09  (proposed) statement changed                         FAC-1377
  ! RULE-FACT_02  validated, different content: not modified           FAC-1290
  ? "Loyalty discount cap" resembles RULE-031: ignored                 FAC-1388

2 additions · 1 update · 1 conflict · 1 likely duplicate
Apply? [y/N]
```

### 5.2 Configuration

Each Recipe receives only its own block (11, section 5.2). Credentials come from environment variables. Answers are never set here.

```toml
[recipe.jira-import]
url = "https://acme.atlassian.net"
edition = "auto"
pattern = '(?m)^[ \t]*RULE[ \t]+(?P<code>[A-Za-z0-9_-]+)[ \t]*:[ \t]*(?P<title>.+?)[ \t]*$'
```

V1 settings of `jira-import` and `jira-ticket-import`: `url`, `edition` and `pattern`, plus `board` for `jira-ticket-import`. The page size, timeout and retries of `jira_api` keep their defaults and are not settings.

### 5.3 JSON output

To be redesigned with Recipes (11, section 8). The schema planned before, `rulelink/import-outcome/v1`, listed the changes, a report (additions, updates, conflicts, duplicates, ignored items, each with its source reference) and the cursor.

## 6. Interactions

See [11, section 6](11-recipes.md#6-interactions) for a full run. Inside a Recipe, the import logic is used as follows:

```mermaid
sequenceDiagram
    autonumber
    participant R as Import Recipe
    participant J as jira_api
    participant IMP as rulelink-import
    participant SRC as Source (02)

    R->>J: read the chosen issues (paginated)
    J-->>R: issues as plain text
    R->>IMP: extract, map
    R->>SRC: read_ruleset()
    R->>IMP: reconcile with the Rule set, allocate Identifiers
    IMP-->>R: Rules to create, skipped items
    R->>SRC: write
```

## 7. Tests and acceptance criteria

- Recorded Jira Cloud and Data Center response sets, replayed with `wiremock`, including pagination, `429` and unknown ADF nodes.
- An issue containing 3 rules in the default format yields 3 candidates with the same origin.
- Replaying the same import produces no change (idempotence).
- The manual Jira → JSON flow of the recent build is reproduced with no manual touch-up (internal-use criterion).

## 8. Open points

No open points remain. One option was considered and rejected.

- **Importing issue comments**: rejected. A rule clarified in a comment must be folded back into the ticket description, which is the only text the importer reads. Comments add noise (discussion, acknowledgements) and per-tracker parsing cost, and they would hide incomplete tickets.
