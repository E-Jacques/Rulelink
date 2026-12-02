//! `rulelink rules edit`: change a proposed Rule and keep its Identifier.

use rulelink_e2e::{Repo, Run};
use serde_json::{Value, json};

const SOURCE: &str = "rules/rules.json";

/// An initialised project holding RULE-001, a proposed Rule with every field set, and
/// RULE-002, a bare proposed Rule.
fn with_rules() -> Repo {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    let first = repo.run(&[
        "rules",
        "add",
        "--title",
        "VAT rounding",
        "--statement",
        "VAT is rounded.",
        "--app",
        "billing",
        "--module",
        "VAT",
        "--covered",
        "B2B invoices",
        "--excluded",
        "Export",
    ]);
    assert_eq!(first.code, 0, "stderr: {}", first.stderr);
    let second = repo.run(&["rules", "add", "--title", "Two", "--statement", "S"]);
    assert_eq!(second.code, 0, "stderr: {}", second.stderr);
    repo
}

fn edit(repo: &Repo, extra: &[&str]) -> Run {
    let mut args = vec!["rules", "edit"];
    args.extend_from_slice(extra);
    repo.run(&args)
}

/// The stored Rule with Identifier `id`, as JSON.
fn rule(repo: &Repo, id: &str) -> Value {
    let source: Value =
        serde_json::from_str(&repo.read(SOURCE).expect("source")).expect("valid JSON");
    source["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .find(|r| r["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no {id}"))
}

#[test]
fn documented_example_changes_the_title_and_replaces_the_covered_cases() {
    let repo = with_rules();
    let run = edit(
        &repo,
        &[
            "RULE-001",
            "--title",
            "Line-level VAT rounding",
            "--covered",
            "B2B invoices",
            "--covered",
            "B2C invoices",
        ],
    );
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert!(run.stdout.contains("RULE-001"), "stdout: {}", run.stdout);
    assert_eq!(
        rule(&repo, "RULE-001"),
        json!({
            "id": "RULE-001",
            "title": "Line-level VAT rounding",
            "statement": "VAT is rounded.",
            "status": "proposed",
            "applications": ["billing"],
            "module": "VAT",
            "scope": { "covered": ["B2B invoices", "B2C invoices"], "excluded": ["Export"] }
        })
    );
}

#[test]
fn each_option_changes_only_its_field() {
    let repo = with_rules();
    let run = edit(
        &repo,
        &[
            "RULE-001",
            "--statement",
            "New statement.",
            "--app",
            "web",
            "--module",
            "Tax",
            "--excluded",
            "Refunds",
            "--related",
            "RULE-002",
        ],
    );
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert_eq!(
        rule(&repo, "RULE-001"),
        json!({
            "id": "RULE-001",
            "title": "VAT rounding",
            "statement": "New statement.",
            "status": "proposed",
            "applications": ["web"],
            "module": "Tax",
            "scope": { "covered": ["B2B invoices"], "excluded": ["Refunds"] },
            "related": ["RULE-002"]
        })
    );
    assert_eq!(rule(&repo, "RULE-002")["title"], "Two");
}

#[test]
fn the_source_stays_in_canonical_form() {
    let repo = with_rules();
    assert_eq!(edit(&repo, &["RULE-002", "--title", "Renamed"]).code, 0);
    let after = repo.read(SOURCE).expect("source");
    assert_eq!(repo.run(&["rules", "format"]).code, 0);
    assert_eq!(repo.read(SOURCE).expect("source"), after);
}

#[test]
fn refused_edits_leave_the_source_untouched() {
    let repo = with_rules();
    assert_eq!(repo.run(&["rules", "approve", "RULE-002"]).code, 0);
    let before = repo.read(SOURCE);
    let long = "x".repeat(121);
    for (args, names) in [
        (vec!["RULE-002", "--title", "T"], "validated"),
        (vec!["RULE-009", "--title", "T"], "RULE-009"),
        (vec!["RULE-001"], "--title"),
        (vec!["RULE-001", "--title", " "], "title"),
        (
            vec!["RULE-001", "--title", long.as_str()],
            "title is too long",
        ),
        (vec!["RULE-001", "--statement", "Bell \u{7}"], "U+0007"),
        (vec!["RULE-001", "--app", "a", "--app", " a"], "application"),
        (vec!["RULE-001", "--covered", " "], "covered case"),
        (vec!["RULE-001", "--module", ""], "module"),
        (
            vec!["RULE-001", "--related", "RULE-002", "--related", "RULE-002"],
            "RULE-002",
        ),
        (vec!["RULE-001", "--related", "RULE-009"], "RULE-009"),
        (vec!["RULE-001", "--related", "RULE-001"], "itself"),
        (vec![" ", "--title", "T"], "Identifier"),
    ] {
        let run = edit(&repo, &args);
        assert_eq!(run.code, 2, "args {args:?}, stderr: {}", run.stderr);
        assert!(
            run.stderr.contains(names),
            "args {args:?} should name {names}, stderr: {}",
            run.stderr
        );
        assert!(
            !run.stderr.contains("unrecognized"),
            "args {args:?}, stderr: {}",
            run.stderr
        );
        assert_eq!(repo.read(SOURCE), before, "args {args:?}");
    }
}

#[test]
fn a_shared_identifier_is_a_source_error() {
    let repo = with_rules();
    let source = repo.read(SOURCE).expect("source");
    repo.write(
        SOURCE,
        &source.replace("\"id\": \"RULE-002\"", "\"id\": \"RULE-001\""),
    );
    let before = repo.read(SOURCE);
    let run = edit(&repo, &["RULE-001", "--title", "T"]);
    assert_eq!(run.code, 3, "stderr: {}", run.stderr);
    assert!(run.stderr.contains(SOURCE), "stderr: {}", run.stderr);
    assert_eq!(repo.read(SOURCE), before);
}

#[test]
fn an_edit_to_the_stored_values_says_nothing_changed() {
    let repo = with_rules();
    let before = repo.read(SOURCE);
    let run = edit(&repo, &["RULE-002", "--title", "Two"]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert!(
        run.stdout.contains("nothing changed"),
        "stdout: {}",
        run.stdout
    );
    assert_eq!(repo.read(SOURCE), before);
}

#[test]
fn an_edit_that_changes_nothing_does_not_rewrite_a_hand_formatted_source() {
    let repo = with_rules();
    let canonical = repo.read(SOURCE).expect("source");
    let compact: Value = serde_json::from_str(&canonical).expect("json");
    let hand_formatted = compact.to_string();
    repo.write(SOURCE, &hand_formatted);
    let run = edit(&repo, &["RULE-002", "--title", "Two"]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert_eq!(repo.read(SOURCE).as_deref(), Some(hand_formatted.as_str()));
}
