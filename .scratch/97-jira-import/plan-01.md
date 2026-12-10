# Plan 01: the `jira-import` Recipe and Recipe settings (#97)

## Slices

1. **Recipe settings.** `rulelink-config` reads `[recipe]`: one sub-table per identifier the caller lists (`AdapterCatalog::recipes`), kept raw in `Loaded::recipes`. An unknown name is refused with a suggestion; `x-` names pass. `Workspace::recipe_settings(id)` hands a Recipe its own table (empty if absent). The Recipe checks it in `create`, so a wrong `jira-import` table never stops another command.
2. **Extraction.** `rulelink-import` gains `RegexExtractor` (Strategy, 05 §4.2): a pattern with a required `title` group and optional `statement` and `module` groups; `extract(item)` gives 0..n candidates, each with the item's origin. `Proposals::from_candidates` labels each candidate (the issue key); a candidate that is not a valid draft is returned as refused with its reason.
3. **Labels.** `Outcome` carries the candidate's label instead of its number (`proposal 2` for a file, `FAC-12` for Jira); `SameStatement::Proposal { label, title }` (the title tells apart Rules of one issue). The file-import output is unchanged.
4. **Recipe.** `rulelink-recipes::JiraImport`: settings `url`, `edition`, `pattern`; `prepare` connects (`RULELINK_JIRA_EMAIL`, `RULELINK_JIRA_TOKEN`) and maps missing or refused credentials to `NeedsAuthentication`; `next` asks `jql`, searches, extracts, imports, summarises. A query Jira refuses (`400`) is a `Reject`, so a typed query is asked again.

## Interfaces

```rust
// rulelink-config
pub struct AdapterCatalog<'a> { sources, scanner, pub recipes: &'a [&'static str] }
pub struct Loaded { configuration, source, source_path, pub recipes: BTreeMap<&'static str, RawTable> }

// rulelink-import
pub struct RegexExtractor; impl RegexExtractor {
    pub fn new(pattern: &str) -> Result<Self, PatternError>;
    pub fn extract(&self, label: &str, text: &str, origin: &Origin) -> Vec<Candidate>;
}
pub struct Candidate { pub label: String, pub title: String, pub statement: String, pub module: Option<String>, pub origin: Origin }
impl Proposals { pub fn from_candidates(c: Vec<Candidate>) -> (Self, Vec<Refused>) }
```

## Misuse

- The pattern is user input compiled once in `create`; the `regex` crate has linear-time matching and a size limit, so a pattern cannot hang a run.
- Settings never hold credentials or Answers.

## input-boundaries

| input             | check                                | error                           | test |
| ----------------- | ------------------------------------ | ------------------------------- | ---- |
| `[recipe.<name>]` | name is a Recipe of this version     | config error, suggestion        | e2e  |
| `url`             | required, `http(s)://`, no `?`/`#`   | config error naming the key     | e2e  |
| `edition`         | `auto`, `cloud`, `data-center`       | config error listing the values | e2e  |
| `pattern`         | compiles; has a `title` group        | config error                    | e2e  |
| credentials       | present, accepted by `/myself`       | exit 4 naming the variable      | e2e  |
| `jql`             | one non-blank value; Jira accepts it | Reject (asked again)            | unit |
| issue text        | candidate valid as a draft           | listed as not imported          | unit |

## Dependent tickets

| ticket                   | reuses                                                                                                   |
| ------------------------ | -------------------------------------------------------------------------------------------------------- |
| #98 `jira-ticket-import` | settings parsing (`url`, `edition`, `pattern`), `prepare`, `RegexExtractor`, labelled import and summary |

Missing for #98, added after review: the `jira_settings!` macro takes the Recipe's own properties (`board`) and `settings` returns the parsed map with the `JiraSource`.
