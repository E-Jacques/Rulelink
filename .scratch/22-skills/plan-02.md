# Plan 02: review of #77 (skills)

Decisions taken with the maintainer on the review of #77 (2026-12-01):

1. **`rulelink-consult` is read-only** and short (~20 lines): a sheet of the read-only commands (`context`, `rules search`, `rules list`, `explain`, `where`, `check`) and what their output holds. It writes no Annotation. This departs from #22 ("After: write each `@rule` comment"), so it is recorded on the PR.
2. **`rulelink-retrodoc` becomes `rulelink-bootstrap`**, user-invoked only (`disable-model-invocation: true`): it builds the first Rule set of an existing codebase. It gains `reference/rule-structure.md`: a Rule is one atomic functional requirement, every business decision gets one, with granularity tests.
3. **Annotations hold only `@rule <ID>`.** Placement, bootstrap only: 1) the documentation comment of the function whose body implements the Rule(s), 2) otherwise above the line that applies it. A Python docstring is not a comment for the scan: a `#` line above `def`.
4. **`reference/check-report.md` is generated** from `docs/public/concepts/findings.md` and `docs/public/cli/check.md` by `cargo xtask skills-lint --write`; `skills-lint` fails when a copy differs. Per-code advice is dropped: it would not follow the pages.
5. **Guide headings** say what the skills do: "Read the Rules with `rulelink-consult`", "Build the Rules of an existing codebase with `rulelink-bootstrap`".

## Interface

```rust
pub fn run(write: bool) -> Result<(), String>;                      // skills-lint [--write]
fn check_report(findings_page: &str, check_page: &str) -> Result<String, String>;
fn check_reports(root: &Path, expected: &str) -> Vec<String>;      // one problem per stale copy
fn write_reports(root: &Path, expected: &str) -> Result<(), String>;
```

A missing table on either page is an error, never an empty section. Rows copied from the pages keep their link text and lose the target, which would not resolve in a skill.

**Misuse.** Editing a generated `check-report.md` by hand fails the lint. Changing the Findings page without `--write` fails the lint with the command to run.

**Ownership.** The Findings page owns codes, names, meanings and levels; the `check` page owns the JSON fields and exit codes. The xtask only copies.
