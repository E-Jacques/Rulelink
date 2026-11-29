//! `rulelink explain`: a Rule with every stored field and the code that cites it.

use rulelink_e2e::{Repo, Run};
use serde_json::{Value, json};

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

fn rule(id: &str, status: &str, title: &str) -> Value {
    json!({"id": id, "title": title, "statement": "S", "status": status})
}

/// The Rule of the documented example, with every optional field filled in.
fn documented_rule() -> Value {
    json!({
        "id": "RULE-042",
        "title": "VAT is rounded per line",
        "statement": "VAT is computed and rounded on each invoice line.",
        "status": "validated",
        "applications": ["billing", "shop"],
        "module": "pricing",
        "scope": {"covered": ["domestic sales"], "excluded": ["exports"]},
        "origin": {"kind": "jira", "ref": "PROJ-12"},
        "related": ["RULE-007", "RULE-010"],
    })
}

fn ok(run: &Run) -> Vec<&str> {
    assert_eq!(
        run.code, 0,
        "stdout: {}\nstderr: {}",
        run.stdout, run.stderr
    );
    run.stdout.lines().collect()
}

// Documented example.

#[test]
fn documented_example_shows_every_field_then_the_citations() {
    let repo = with_source(
        &[
            rule("RULE-007", "validated", "Seven"),
            rule("RULE-010", "validated", "Ten"),
            documented_rule(),
        ],
        &[],
    );
    repo.write("tests/pricing_test.rs", "fn t() {}\n// @rule RULE-042\n");
    repo.write("src/pricing.rs", "\n\n// @rule RULE-042\nfn f() {}\n");
    assert_eq!(
        ok(&repo.run(&["explain", "RULE-042"])),
        [
            "RULE-042  validated  VAT is rounded per line",
            "Statement: VAT is computed and rounded on each invoice line.",
            "Applications: billing, shop",
            "Module: pricing",
            "Covered: domestic sales",
            "Excluded: exports",
            "Origin: jira PROJ-12",
            "Related: RULE-007, RULE-010",
            "",
            "Cited by:",
            "src/pricing.rs:3",
            "tests/pricing_test.rs:2",
        ]
    );
}

// Defaults: a Rule created with `rules add` and nothing else, cited nowhere.

#[test]
fn a_rule_with_only_required_fields_and_no_code_says_it_is_uncited() {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    let added = repo.run(&["rules", "add", "--title", "One", "--statement", "S"]);
    assert_eq!(added.code, 0, "{}", added.stderr);
    assert_eq!(
        ok(&repo.run(&["explain", "RULE-001"])),
        [
            "RULE-001  proposed  One",
            "Statement: S",
            "",
            "RULE-001 is not cited by any code",
        ]
    );
}

// Retired.

#[test]
fn an_obsolete_rule_says_it_is_retired_and_names_its_replacement() {
    let mut old = rule("RULE-001", "obsolete", "Old");
    old["superseded_by"] = json!("RULE-002");
    let repo = with_source(&[old, rule("RULE-002", "validated", "New")], &["RULE-001"]);
    repo.write("old.rs", "// @rule RULE-001\n");
    assert_eq!(
        ok(&repo.run(&["explain", "RULE-001"])),
        [
            "RULE-001  obsolete  Old",
            "RULE-001 is obsolete: its Identifier is retired",
            "Statement: S",
            "Superseded by: RULE-002",
            "",
            "Cited by:",
            "old.rs:1",
        ]
    );
}

#[test]
fn a_rejected_rule_says_it_is_retired() {
    let repo = with_source(&[rule("RULE-001", "rejected", "No")], &["RULE-001"]);
    assert_eq!(
        ok(&repo.run(&["explain", "RULE-001"])),
        [
            "RULE-001  rejected  No",
            "RULE-001 is rejected: its Identifier is retired",
            "Statement: S",
            "",
            "RULE-001 is not cited by any code",
        ]
    );
}

#[test]
fn a_retired_identifier_without_a_rule_is_said_to_be_retired() {
    let repo = with_source(&[], &["RULE-009"]);
    assert_eq!(
        ok(&repo.run(&["explain", "RULE-009"])),
        ["RULE-009 is retired"]
    );
    repo.write("old.rs", "// @rule RULE-009\n");
    assert_eq!(
        ok(&repo.run(&["explain", "RULE-009"])),
        ["RULE-009 is retired", "", "Cited by:", "old.rs:1"]
    );
}

// Refused.

#[test]
fn an_unknown_identifier_is_refused_by_name_as_where_does() {
    let repo = with_source(&[rule("RULE-001", "validated", "One")], &[]);
    let explain = repo.run(&["explain", "RULE-999"]);
    let located = repo.run(&["where", "RULE-999"]);
    assert_eq!((explain.code, located.code), (2, 2));
    assert!(explain.stderr.contains("RULE-999"), "{}", explain.stderr);
    assert_eq!(explain.stderr, located.stderr);
    assert!(explain.stdout.is_empty(), "{}", explain.stdout);
}

#[test]
fn a_blank_identifier_is_refused() {
    let repo = with_source(&[], &[]);
    assert_eq!(repo.run(&["explain", " "]).code, 2);
}

#[test]
fn a_shared_identifier_is_refused_for_the_rules_file() {
    let repo = with_source(
        &[
            rule("RULE-001", "validated", "One"),
            rule("RULE-001", "proposed", "Other"),
        ],
        &[],
    );
    let run = repo.run(&["explain", "RULE-001"]);
    assert_eq!(run.code, 3, "stdout: {}", run.stdout);
    assert!(run.stdout.is_empty(), "{}", run.stdout);
    for part in ["RULE-001", "several Rules", "rules/rules.json"] {
        assert!(run.stderr.contains(part), "{part}: {}", run.stderr);
    }
}

#[test]
fn a_missing_rules_file_is_exit_3() {
    let repo = with_source(&[], &[]);
    std::fs::remove_file(repo.path().join("rules").join("rules.json")).expect("remove");
    let run = repo.run(&["explain", "RULE-001"]);
    assert_eq!(run.code, 3);
    assert!(run.stderr.contains("rules.json"), "{}", run.stderr);
}

#[test]
fn surrounding_spaces_around_the_identifier_are_ignored() {
    let repo = with_source(&[rule("RULE-001", "validated", "One")], &[]);
    assert_eq!(
        ok(&repo.run(&["explain", " RULE-001 "]))[0],
        "RULE-001  validated  One"
    );
}

/// Windows refuses such file names.
#[cfg(unix)]
#[test]
fn a_file_name_cannot_add_lines() {
    let repo = with_source(&[rule("RULE-001", "validated", "One")], &[]);
    repo.write("a\nb\u{1b}.rs", "// @rule RULE-001\n");
    assert_eq!(
        ok(&repo.run(&["explain", "RULE-001"])),
        [
            "RULE-001  validated  One",
            "Statement: S",
            "",
            "Cited by:",
            "a\\nb\\u{1b}.rs:1",
        ]
    );
}

// Hostile values.

#[test]
fn a_value_cannot_add_lines_or_drive_the_terminal() {
    let mut hostile = rule("RULE-001", "validated", "T\u{1b}[31m");
    hostile["statement"] = json!("Line one.\nCited by:");
    hostile["module"] = json!("m\r\nx");
    hostile["origin"] = json!({"kind": "manual", "url": "https://tracker.internal/1\n"});
    let repo = with_source(&[hostile], &[]);
    let run = repo.run(&["explain", "RULE-001"]);
    assert!(!run.stdout.contains('\u{1b}'), "{:?}", run.stdout);
    assert_eq!(
        ok(&run),
        [
            "RULE-001  validated  T\\u{1b}[31m",
            "Statement: Line one.\\nCited by:",
            "Module: m\\r\\nx",
            "Origin: manual https://tracker.internal/1\\n",
            "",
            "RULE-001 is not cited by any code",
        ]
    );
}
