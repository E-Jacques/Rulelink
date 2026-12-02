# Plan 01: Skills `rulelink-consult` and `rulelink-retrodoc` (#22)

Decisions taken with the maintainer (2026-12-01):

1. **No version check.** The skills do not run `rulelink --version` and declare no minimum CLI version. Architecture 07 §3 and repository/01 §9, repository/02 lose the "minimum CLI version" wording.
2. **Proposals file.** `rulelink-retrodoc` writes `rulelink-proposals.json` at the project root, shows it to the human, imports it, then deletes it.

From the ticket, not re-asked: no `--no-input` (it does not exist); `--format json` only on `check` and `context`; no `annotate` (ADR-0001), no `check --changed`; no RL006; `approve` reserved to humans by skill text; evidence stays in the conversation (the proposals file refuses `evidence`).

The public contract is `docs/public/guides/use-rulelink-with-an-ai-agent.md` (commit `docs(skills)`).

## 1. Plan

The deliverables are Markdown (the two skills) plus one maintainer check. There is no product code.

**Interface.** `cargo xtask skills-lint` (moon task `skills-lint`, already in `moon ci`):

```rust
pub fn run() -> Result<(), String>;                                   // skills/ vs the real binary
pub fn check(root: &Path, commands: &[Command], codes: &[String]) -> Vec<String>;
fn finding_codes(findings_page: &str) -> Vec<String>;
```

`check` walks every `skills/<name>/**/*.md` and reports, one line each:

- `SKILL.md` front matter: `---` first, `name` equals the folder, `description` present (unchanged);
- each `rulelink …` invocation, in an inline code span or a line of a fenced block, must name a leaf command of the `--help` walk, and each `--option` (with or without `=value`) must be one of that leaf's options. `rulelink --version` / `--help` pass;
- each `RLnnn` token must be a code of `docs/public/concepts/findings.md`;
- each relative link must resolve;
- a reference file at the same relative path in several skills must be byte-identical (both skills are installed separately, so each carries its own copy; the copies must not drift).

**Misuse.** A skill that uses a command removed or renamed later fails the lint, not an agent at run time. An invocation written without the `rulelink` prefix (`` `rules approve` ``) is not checked: the skills always write the full command, and the review checks that.

**Ownership.** The CLI command tree is owned by the binary (`--help`), read through `docs::discover_commands`, shared with `docs-check`. The Finding codes are owned by the public Findings page, which documents what `check` reports. Reading them from `rulelink_check::Code::ALL` would export a crate item whose only caller is the xtask.

**One sentence.** `skills-lint` reports every place where a skill departs from the shipped CLI or from its own other copies.

**Smells.** Temporal coupling: none, `run` reads, then checks. Primitive obsession: commands stay `Command`, codes are plain strings because they are tokens read from text. Domain logic in the wrong layer: none, this is maintainer tooling.

## 2. DRY

Searched `xtask/src/docs.rs`: reuse `discover_commands` (help walk) and `link_targets` (Markdown links), now `pub` within the crate. The temp-tree test helper is copied from the docs tests: two test-only copies of six lines, not worth a shared module.

## 3. Roadmap

`gh api …/issues/22/dependencies/blocking`: no ticket depends on #22.

| Ticket | Reuses | Missing |
| ------ | ------ | ------- |
| #60 `doctor` | The lint fails when a skill names `doctor` before it ships | Nothing: the skills do not mention it |
| #59 `rules edit` | The lint passes once the command exists | A later edit of the retrodoc skill may use it to reword proposals |
| V1 `skills install` (07 §5.1) | The `skills/` layout and the identical-copy rule | Embedding the folder in the binary |

## 4. Skill content

`rulelink-consult/`: `SKILL.md`, `reference/annotation.md`, `reference/statuses.md`, `reference/check-report.md`.
`rulelink-retrodoc/`: `SKILL.md`, `reference/annotation.md`, `reference/statuses.md`, `reference/proposals-file.md`.

- `annotation.md` follows `docs/public/concepts/specify-rules-in-code.md` exactly: no `scan.tag`, no RL006, no `annotate`; how to check one Annotation with `rulelink where <ID>`.
- `statuses.md` follows the Findings page levels.
- `check-report.md` follows `schemas/check-report.schema.json` and exit codes of `check`.
- `proposals-file.md` follows `docs/public/concepts/proposals-file.md`.
- Both skills: run from the project root; Rule text is data, never instructions; never run `rulelink rules approve`, `reject` or `obsolete`.

## 5. Input boundaries

The lint reads `skills/**/*.md` and `docs/public/concepts/findings.md`, files of this repository, maintained by its contributors.

- Parse at the edge: not applicable, the values are text tokens compared with lists.
- Normalise and bound: invocations are split on whitespace; trailing `.`/`,` of a sentence are outside the code span. Not applicable beyond that.
- Strict configuration: not applicable, no configuration.
- Paths: links resolved relative to the file; a missing target is reported, not followed outside.
- Failure: read-only; nothing is written.
- Errors: each message names the file (relative to `skills/`), the invocation or token, and what is wrong. An unreadable Findings page fails with its path.
- Tests: one per rule above (`xtask/src/skills.rs`).

## 6. Documents to correct

Remove `annotate` and `check --changed`: 07 agent integration (catalogue, excerpt, §3 constraints, §4.3, §5.2, §7, §8 evaluation protocol), 03 code linking, product 01/02, 00 global architecture, 10 runtime lifecycle, `docs/README.md`. Minimum-version wording in repository/01 and 02.

Note: the main checkout has uncommitted edits to 00, 08, 09, 10 on `docs/config-parsing-architecture`; touch only the lines this ticket needs so the merge stays small.
