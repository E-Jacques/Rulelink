//! `rulelink recipe exec`: what every Recipe run shares, shown with `file-import`.

use rulelink_e2e::{Repo, Run};

const SOURCE: &str = "rules/rules.json";

fn initialised() -> Repo {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    repo.write(
        "proposals.json",
        r#"{"proposals": [{"title": "T", "statement": "S"}]}"#,
    );
    repo
}

fn exec(repo: &Repo, extra: &[&str]) -> Run {
    let mut args = vec!["recipe", "exec"];
    args.extend_from_slice(extra);
    repo.run(&args)
}

/// Runs a Recipe that must be refused with `code`, and checks the Source is untouched.
fn refused(repo: &Repo, args: &[&str], code: i32) -> String {
    let before = repo.read(SOURCE);
    let run = exec(repo, args);
    assert_eq!(
        run.code, code,
        "stdout: {}, stderr: {}",
        run.stdout, run.stderr
    );
    assert_eq!(run.stdout, "");
    assert_eq!(repo.read(SOURCE), before);
    run.stderr
}

#[test]
fn an_unknown_recipe_is_an_input_error_naming_it() {
    let repo = initialised();
    let stderr = refused(&repo, &["jira-ticket-imprt"], 2);
    assert!(stderr.contains("`jira-ticket-imprt`"), "{stderr}");
    assert!(stderr.contains("file-import"), "{stderr}");
}

#[test]
fn an_answer_without_equals_sign_or_identifier_is_an_input_error() {
    let repo = initialised();
    for answer in ["proposals.json", "=proposals.json"] {
        let stderr = refused(&repo, &["file-import", "--answer", answer], 2);
        assert!(stderr.contains(answer), "{answer}: {stderr}");
        assert!(stderr.contains("<id>=<value>"), "{answer}: {stderr}");
    }
}

#[test]
fn the_value_keeps_everything_after_the_first_equals_sign() {
    let repo = initialised();
    repo.write(
        "a=b.json",
        r#"{"proposals": [{"title": "T", "statement": "S"}]}"#,
    );
    let run = exec(&repo, &["file-import", "--answer", "path=a=b.json"]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert_eq!(
        run.stdout,
        "Created RULE-001 (proposed): T\n1 created, 0 skipped\n"
    );
}

#[test]
fn an_unknown_answer_is_a_warning_and_the_run_goes_on() {
    let repo = initialised();
    let run = exec(
        &repo,
        &[
            "file-import",
            "--answer",
            "path=proposals.json",
            "--answer",
            "sprint=42",
        ],
    );
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert_eq!(
        run.stderr,
        "rulelink: warning: --answer sprint: no Question of file-import has this identifier; \
         it asked: path\n"
    );
    assert!(
        run.stdout.ends_with("1 created, 0 skipped\n"),
        "{}",
        run.stdout
    );
}

#[test]
fn a_refused_answer_given_in_advance_stops_the_run_with_the_reason() {
    let repo = initialised();
    let stderr = refused(
        &repo,
        &[
            "file-import",
            "--answer",
            "path=proposals.json",
            "--answer",
            "path=other.json",
        ],
        2,
    );
    assert!(stderr.contains("--answer path"), "{stderr}");
    assert!(stderr.contains("one value"), "{stderr}");
}

#[test]
fn without_init_the_command_explains_what_to_do() {
    let repo = Repo::new();
    let run = exec(&repo, &["file-import", "--answer", "path=proposals.json"]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("rulelink init"), "{}", run.stderr);
}

#[test]
fn with_no_one_to_answer_the_run_stops_and_changes_nothing() {
    // The e2e harness gives the process no input: the Question meets the end of input.
    let repo = initialised();
    let stderr = refused(&repo, &["file-import"], 130);
    assert!(stderr.contains("path"), "{stderr}");
}
