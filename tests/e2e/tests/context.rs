//! `rulelink context <path>...`: the Rules the code in some paths cites, as text or JSON.

use rulelink_e2e::{Repo, Run};
use serde_json::{Value, json};

const PAGE: &str = include_str!("../../../docs/public/cli/context.md");

/// A project whose rules file is `rules` and `retired`, in Canonical form.
fn with_source(rules: &[Value], retired: &[&str]) -> Repo {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    let source = json!({"format": 1, "retired": retired, "rules": rules});
    repo.write("rules/rules.json", &source.to_string());
    let formatted = repo.run(&["rules", "format"]);
    assert_eq!(formatted.code, 0, "{}", formatted.stderr);
    repo
}

fn rule(id: &str, status: &str, title: &str, statement: &str) -> Value {
    json!({"id": id, "title": title, "statement": statement, "status": status})
}

/// A file whose numbered lines cite the given Identifiers, the other lines being code.
fn cite(repo: &Repo, file: &str, citations: &[(usize, &str)]) {
    let last = citations.iter().map(|(line, _)| *line).max().unwrap_or(0);
    let text: String = (1..=last)
        .map(|n| {
            citations.iter().find(|(line, _)| *line == n).map_or_else(
                || "code();\n".to_owned(),
                |(_, id)| format!("// @rule {id}\n"),
            )
        })
        .collect();
    repo.write(file, &text);
}

/// The project of the documented example, plus citations the example must not show: one
/// outside `src/billing`, one of an Identifier that has no Rule.
fn documented() -> Repo {
    let mut per_line = rule(
        "RULE-005",
        "validated",
        "VAT is rounded per line",
        "VAT is computed and rounded on each invoice line.",
    );
    per_line["scope"] = json!({"covered": ["domestic sales"], "excluded": ["exports"]});
    let repo = with_source(
        &[
            rule(
                "RULE-003",
                "obsolete",
                "VAT is rounded on the total",
                "VAT is computed on the invoice total, then rounded.",
            ),
            per_line,
            rule(
                "RULE-008",
                "proposed",
                "Discounts apply before VAT",
                "A discount lowers the price before VAT is computed.",
            ),
            rule("RULE-010", "validated", "Elsewhere", "Not in billing."),
        ],
        &["RULE-003"],
    );
    cite(
        &repo,
        "src/billing/vat.rs",
        &[(3, "RULE-003"), (12, "RULE-005")],
    );
    cite(
        &repo,
        "src/billing/total.rs",
        &[(4, "RULE-005"), (6, "RULE-099"), (9, "RULE-008")],
    );
    cite(&repo, "src/shop.rs", &[(1, "RULE-005"), (2, "RULE-010")]);
    repo
}

/// The lines of the first `lang` block after `heading` on the page.
fn page_block(heading: &str, lang: &str) -> Vec<&'static str> {
    let section = PAGE
        .split_once(heading)
        .unwrap_or_else(|| panic!("the page has {heading}"))
        .1;
    section
        .split_once(&format!("```{lang}"))
        .expect("the section has the block")
        .1
        .split_once("```")
        .expect("the block is closed")
        .0
        .trim()
        .lines()
        .collect()
}

fn ok(run: &Run) -> Vec<&str> {
    assert_eq!(
        run.code, 0,
        "stdout: {}\nstderr: {}",
        run.stdout, run.stderr
    );
    run.stdout.lines().collect()
}

/// The published schema, refusing every field it does not declare. Read when the test runs,
/// so the tests build before the schema is generated.
fn closed_schema() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schemas/context-report.schema.json"
    );
    let text = std::fs::read_to_string(path).expect("the schema is published");
    rulelink_e2e::closed(serde_json::from_str(&text).expect("the schema is JSON"))
}

/// The report printed by `run`, checked against the published schema.
fn report(run: &Run) -> Value {
    assert_eq!(run.code, 0, "{}", run.stderr);
    let report: Value = serde_json::from_str(&run.stdout)
        .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {}{}", run.stdout, run.stderr));
    let errors: Vec<String> = jsonschema::validator_for(&closed_schema())
        .expect("the schema is a valid JSON Schema")
        .iter_errors(&report)
        .map(|error| format!("{} at {}", error, error.instance_path()))
        .collect();
    assert_eq!(errors, Vec::<String>::new());
    report
}

fn ids(report: &Value) -> Vec<&str> {
    report["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .filter_map(|r| r["id"].as_str())
        .collect()
}

// Documented examples.

#[test]
fn the_documented_example_prints_the_documented_text() {
    let repo = documented();
    assert_eq!(
        ok(&repo.run(&["context", "src/billing"])),
        page_block("## Example", "text")
    );
}

#[test]
fn the_documented_json_example_prints_the_documented_report() {
    let run = documented().run(&["context", "src/billing", "--format", "json"]);
    assert_eq!(
        run.stdout.lines().collect::<Vec<_>>(),
        page_block("## JSON report", "json")
    );
    assert_eq!(run.stderr, "");
    report(&run);
}

// Defaults: one unannotated file, human format.

#[test]
fn a_file_without_annotations_gives_an_empty_result() {
    let repo = with_source(&[rule("RULE-001", "validated", "One", "S")], &[]);
    repo.write("src/new.rs", "fn main() {}\n");
    assert_eq!(
        ok(&repo.run(&["context", "src/new.rs"])),
        ["No Rule is cited in the given paths"]
    );
    assert_eq!(
        report(&repo.run(&["context", "src/new.rs", "--format", "json"])),
        json!({"schema": "rulelink/context-report/v1", "rules": []})
    );
}

// Paths.

#[test]
fn several_paths_are_merged_without_repeating_a_location() {
    let repo = documented();
    let run = repo.run(&[
        "context",
        "src/shop.rs",
        "src/billing",
        "./src/billing/vat.rs",
        "--format",
        "json",
    ]);
    let report = report(&run);
    assert_eq!(
        ids(&report),
        ["RULE-003", "RULE-005", "RULE-008", "RULE-010"]
    );
    assert_eq!(
        report["rules"][1]["locations"],
        json!([
            {"file": "src/billing/total.rs", "line": 4},
            {"file": "src/billing/vat.rs", "line": 12},
            {"file": "src/shop.rs", "line": 1},
        ])
    );
}

#[test]
fn a_path_is_shown_from_the_project_root_however_it_is_typed() {
    let repo = documented();
    let plain = repo.run(&["context", "src/billing"]);
    let dotted = repo.run(&["context", "./src/./billing/"]);
    let absolute = repo.path().join("src").join("billing");
    let absolute = repo.run(&["context", absolute.to_str().expect("UTF-8 path")]);
    assert_eq!(ok(&dotted), ok(&plain));
    assert_eq!(ok(&absolute), ok(&plain));
}

#[test]
fn the_project_root_gives_every_cited_rule() {
    let report = report(&documented().run(&["context", ".", "--format", "json"]));
    assert_eq!(
        ids(&report),
        ["RULE-003", "RULE-005", "RULE-008", "RULE-010"]
    );
}

#[test]
fn a_named_file_is_read_even_if_the_scan_skips_it() {
    let repo = with_source(&[rule("RULE-001", "validated", "One", "S")], &[]);
    repo.write(".rulelinkignore", "generated.rs\n");
    cite(&repo, "generated.rs", &[(1, "RULE-001")]);
    cite(&repo, ".hidden/tool.rs", &[(1, "RULE-001")]);
    let named = report(&repo.run(&[
        "context",
        "generated.rs",
        ".hidden/tool.rs",
        "--format",
        "json",
    ]));
    assert_eq!(
        named["rules"][0]["locations"],
        json!([
            {"file": ".hidden/tool.rs", "line": 1},
            {"file": "generated.rs", "line": 1},
        ])
    );
    assert_eq!(
        ok(&repo.run(&["context", "."])),
        ["No Rule is cited in the given paths"]
    );
}

#[test]
fn inside_a_named_directory_the_usual_exclusions_apply() {
    let repo = with_source(&[rule("RULE-001", "validated", "One", "S")], &[]);
    let config = repo.read("rulelink.toml").expect("config");
    repo.write(
        "rulelink.toml",
        &format!("{config}\n[scan]\nexclude = [\"src/generated/**\"]\n"),
    );
    cite(&repo, "src/generated/out.rs", &[(1, "RULE-001")]);
    assert_eq!(
        ok(&repo.run(&["context", "src"])),
        ["No Rule is cited in the given paths"]
    );
}

#[test]
fn a_binary_file_is_never_read() {
    let repo = with_source(&[rule("RULE-001", "validated", "One", "S")], &[]);
    repo.write("blob.bin", "\0\0// @rule RULE-001\n");
    assert_eq!(
        ok(&repo.run(&["context", "blob.bin"])),
        ["No Rule is cited in the given paths"]
    );
}

#[test]
fn a_missing_path_is_refused_by_name() {
    let repo = documented();
    let run = repo.run(&["context", "src/billing", "src/nope.rs"]);
    assert_eq!(run.code, 2, "{}", run.stdout);
    assert!(run.stderr.contains("src/nope.rs"), "{}", run.stderr);
    assert!(run.stdout.is_empty(), "{}", run.stdout);
}

#[test]
fn a_path_outside_the_project_is_refused() {
    let repo = documented();
    let parent = repo.run(&["context", ".."]);
    assert_eq!(parent.code, 2, "{}", parent.stdout);
    assert!(parent.stderr.contains(".."), "{}", parent.stderr);
    assert!(parent.stdout.is_empty(), "{}", parent.stdout);
    let outside = tempfile::tempdir().expect("dir");
    let outside = repo.run(&["context", outside.path().to_str().expect("UTF-8 path")]);
    assert_eq!(outside.code, 2, "{}", outside.stdout);
}

#[test]
fn a_path_is_required() {
    let repo = documented();
    assert_eq!(repo.run(&["context"]).code, 2);
}

// Statuses and Identifiers without a Rule.

#[test]
fn a_rejected_rule_is_flagged_as_retired() {
    let repo = with_source(&[rule("RULE-001", "rejected", "No", "S")], &["RULE-001"]);
    cite(&repo, "a.rs", &[(1, "RULE-001")]);
    assert_eq!(
        ok(&repo.run(&["context", "a.rs"])),
        [
            "RULE-001  rejected  No",
            "RULE-001 is rejected: its Identifier is retired",
            "Statement: S",
            "Cited by: a.rs:1",
        ]
    );
}

#[test]
fn an_identifier_without_a_rule_is_left_out() {
    let repo = with_source(&[], &["RULE-009"]);
    cite(&repo, "a.rs", &[(1, "RULE-009"), (2, "RULE-099")]);
    assert_eq!(
        ok(&repo.run(&["context", "a.rs"])),
        ["No Rule is cited in the given paths"]
    );
}

// The rules file.

#[test]
fn a_shared_identifier_cited_in_the_paths_stops_the_command() {
    let repo = with_source(
        &[
            rule("RULE-001", "validated", "One", "S"),
            rule("RULE-001", "proposed", "Other", "S"),
            rule("RULE-002", "validated", "Two", "S"),
        ],
        &[],
    );
    cite(&repo, "a.rs", &[(1, "RULE-001")]);
    cite(&repo, "b.rs", &[(1, "RULE-002")]);
    let run = repo.run(&["context", "a.rs"]);
    assert_eq!(run.code, 3, "stdout: {}", run.stdout);
    assert!(run.stdout.is_empty(), "{}", run.stdout);
    for part in ["RULE-001", "several Rules", "rules/rules.json"] {
        assert!(run.stderr.contains(part), "{part}: {}", run.stderr);
    }
    assert_eq!(
        ok(&repo.run(&["context", "b.rs"]))[0],
        "RULE-002  validated  Two"
    );
}

#[test]
fn a_missing_rules_file_is_exit_3() {
    let repo = with_source(&[], &[]);
    repo.write("a.rs", "\n");
    std::fs::remove_file(repo.path().join("rules").join("rules.json")).expect("remove");
    let run = repo.run(&["context", "a.rs"]);
    assert_eq!(run.code, 3);
    assert!(run.stderr.contains("rules.json"), "{}", run.stderr);
}

// Hostile values.

#[test]
fn a_value_cannot_add_lines_or_drive_the_terminal() {
    let mut hostile = rule(
        "RULE-001",
        "validated",
        "T\u{1b}[31m",
        "Line one.\nCited by: x",
    );
    hostile["scope"] = json!({"covered": ["a\r\nb"]});
    let repo = with_source(&[hostile], &[]);
    cite(&repo, "a.rs", &[(1, "RULE-001")]);
    let run = repo.run(&["context", "a.rs"]);
    assert!(!run.stdout.contains('\u{1b}'), "{:?}", run.stdout);
    assert_eq!(
        ok(&run),
        [
            "RULE-001  validated  T\\u{1b}[31m",
            "Statement: Line one.\\nCited by: x",
            "Covered: a\\r\\nb",
            "Cited by: a.rs:1",
        ]
    );
    let json = report(&repo.run(&["context", "a.rs", "--format", "json"]));
    assert_eq!(json["rules"][0]["statement"], "Line one.\nCited by: x");
    assert_eq!(json["rules"][0]["scope"], json!({"covered": ["a\r\nb"]}));
}

/// Windows refuses such file names.
#[cfg(unix)]
#[test]
fn a_file_name_cannot_add_lines() {
    let repo = with_source(&[rule("RULE-001", "validated", "One", "S")], &[]);
    repo.write("a\nb\u{1b}.rs", "// @rule RULE-001\n");
    assert_eq!(
        ok(&repo.run(&["context", "."]))[2],
        "Cited by: a\\nb\\u{1b}.rs:1"
    );
}

#[test]
fn a_named_directory_that_the_scan_skips_gives_nothing() {
    let repo = with_source(&[rule("RULE-001", "validated", "One", "S")], &[]);
    let config = repo.read("rulelink.toml").expect("config");
    repo.write(
        "rulelink.toml",
        &format!("{config}\n[scan]\nexclude = [\"gen/\"]\n"),
    );
    cite(&repo, "gen/x.rs", &[(1, "RULE-001")]);
    cite(&repo, ".github/y.rs", &[(1, "RULE-001")]);
    for named in ["gen", ".github"] {
        assert_eq!(
            ok(&repo.run(&["context", named])),
            ["No Rule is cited in the given paths"],
            "{named}"
        );
    }
}

#[test]
fn a_file_written_as_a_directory_is_refused_as_missing() {
    let repo = documented();
    let run = repo.run(&["context", "src/shop.rs/"]);
    assert_eq!(run.code, 2, "{}", run.stderr);
    assert!(
        run.stderr.contains("src/shop.rs/ does not exist"),
        "{}",
        run.stderr
    );
}
