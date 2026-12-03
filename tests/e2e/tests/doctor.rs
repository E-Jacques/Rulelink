//! `rulelink doctor`: the setup of a project, through the built binary.

use rulelink_e2e::Repo;

fn initialised() -> Repo {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    repo
}

#[test]
fn a_healthy_project_is_reported_as_such() {
    let run = initialised().run(&["doctor"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (
            0,
            "rulelink.toml is valid.\nThe rules file rules/rules.json can be read and has a supported format.\n",
            ""
        )
    );
}

#[test]
fn several_configuration_problems_are_reported_in_one_run() {
    let repo = initialised();
    let config = repo.read("rulelink.toml").expect("config");
    repo.write(
        "rulelink.toml",
        &format!(
            "{}\n[check]\nbogus = 3\n\n[scan]\nexclude = \"a\"\n",
            config.replace("prefix = \"RULE\"", "prefix = \"x y\"")
        ),
    );
    let run = repo.run(&["doctor"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    for problem in ["rules.prefix", "scan.exclude", "check.bogus"] {
        assert!(run.stderr.contains(problem), "{problem}: {}", run.stderr);
    }
}

#[test]
fn a_missing_configuration_is_a_configuration_problem() {
    let run = Repo::new().run(&["doctor"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(run.stderr.contains("rulelink init"), "{}", run.stderr);
}

#[test]
fn a_missing_rules_file_is_a_source_problem() {
    let repo = initialised();
    std::fs::remove_file(repo.path().join("rules/rules.json")).expect("remove");
    let run = repo.run(&["doctor"]);
    assert_eq!((run.code, run.stdout.as_str()), (3, ""));
    assert!(run.stderr.contains("not found"), "{}", run.stderr);
}

#[test]
fn an_unsupported_format_is_a_source_problem() {
    let repo = initialised();
    repo.write("rules/rules.json", r#"{"format":9,"rules":[]}"#);
    let run = repo.run(&["doctor"]);
    assert_eq!((run.code, run.stdout.as_str()), (3, ""));
    assert!(
        run.stderr.contains("unsupported format 9"),
        "{}",
        run.stderr
    );
}

#[test]
fn a_rules_file_that_is_not_json_is_a_source_problem() {
    let repo = initialised();
    repo.write("rules/rules.json", "{ not json");
    let run = repo.run(&["doctor"]);
    assert_eq!((run.code, run.stdout.as_str()), (3, ""));
}

#[test]
fn a_rules_file_of_the_wrong_shape_is_left_to_check() {
    let repo = initialised();
    repo.write("rules/rules.json", r#"{"format":1,"rules":3}"#);
    assert_eq!(repo.run(&["doctor"]).code, 0);
    assert_eq!(repo.run(&["check"]).code, 1);
}

#[test]
fn doctor_changes_no_file_and_runs_no_integrity_check() {
    let repo = initialised();
    // Not Canonical, and two Rules share an Identifier: `check` would report both.
    let text = r#"{"format":1,"rules":[{"id":"RULE-001","title":"T","statement":"S","status":"validated"},{"id":"RULE-001","title":"T","statement":"S","status":"validated"}]}"#;
    repo.write("rules/rules.json", text);
    let config = repo.read("rulelink.toml");
    let run = repo.run(&["doctor"]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(repo.read("rules/rules.json").as_deref(), Some(text));
    assert_eq!(repo.read("rulelink.toml"), config);
}
