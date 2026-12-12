//! `rulelink recipe exec jira-ticket-import`: choose a sprint of a board, then issues of the
//! sprint, and create `proposed` Rules from the Rules written in them, against a fake Jira.

use rulelink_e2e::{Repo, Run};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SOURCE: &str = "rules/rules.json";
const TOKEN: &[(&str, &str)] = &[("RULELINK_JIRA_TOKEN", "secret-token")];

fn initialised(server: &MockServer) -> Repo {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    let config = repo.read("rulelink.toml").expect("rulelink.toml");
    let settings = format!(
        "[recipe.jira-ticket-import]\nurl = \"{}\"\nedition = \"data-center\"\nboard = 12\n",
        server.uri()
    );
    repo.write("rulelink.toml", &format!("{config}\n{settings}"));
    repo
}

fn rules(repo: &Repo) -> Vec<Value> {
    let source: Value = serde_json::from_str(&repo.read(SOURCE).expect("source")).expect("json");
    source["rules"].as_array().cloned().unwrap_or_default()
}

/// Answers `body` once, and only once, to `GET route`.
fn once(route: &str, body: Value) -> Mock {
    Mock::given(method("GET"))
        .and(path(route.to_owned()))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .expect(1)
}

fn issue(key: &str, summary: &str, description: &str) -> Value {
    json!({"key": key, "fields": {"summary": summary, "description": description}})
}

/// Board 12 has the active Sprint 41 and the future Sprint 42; Sprint 41 holds three issues.
async fn jira() -> MockServer {
    let server = MockServer::start().await;
    once("/rest/api/2/myself", json!({})).mount(&server).await;
    let sprints = json!({"isLast": true, "values": [
        {"id": 42, "name": "Sprint 42", "state": "future"},
        {"id": 41, "name": "Sprint 41", "state": "active"}
    ]});
    once("/rest/agile/1.0/board/12/sprint", sprints)
        .mount(&server)
        .await;
    let issues = json!({"total": 3, "issues": [
        issue("FAC-1402", "Number the invoices", "RULE FACT_1 : An invoice is numbered without gaps"),
        issue("FAC-1410", "Cap the discounts", "RULE FACT_2 : A discount is capped at 30%"),
        issue("FAC-1420", "Unrelated", "RULE FACT_3 : Not chosen"),
    ]});
    once("/rest/agile/1.0/sprint/41/issue", issues)
        .mount(&server)
        .await;
    server
}

fn exec(repo: &Repo, answers: &[&str]) -> Run {
    let mut args = vec!["recipe", "exec", "jira-ticket-import"];
    for answer in answers {
        args.extend(["--answer", answer]);
    }
    repo.run_with(&args, TOKEN)
}

#[tokio::test(flavor = "multi_thread")]
async fn every_answer_given_imports_the_rules_of_the_chosen_issues() {
    let server = jira().await;
    let repo = initialised(&server);
    let run = exec(&repo, &["sprint=41", "issue=FAC-1402", "issue=FAC-1410"]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert_eq!(
        run.stdout,
        "Created RULE-001 (proposed): An invoice is numbered without gaps\n\
         Created RULE-002 (proposed): A discount is capped at 30%\n\
         2 created, 0 skipped\n"
    );
    let rules = rules(&repo);
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0]["origin"]["ref"], "FAC-1402");
    // Each list was read once: `expect(1)` is checked when the server drops.
}

#[tokio::test(flavor = "multi_thread")]
async fn choices_typed_in_the_terminal_are_read_by_number() {
    let server = jira().await;
    let repo = initialised(&server);
    let run = repo.run_with_input(&["recipe", "exec", "jira-ticket-import"], TOKEN, "1\n1,2\n");
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert!(
        run.stderr
            .contains("  1. Sprint 41 (active)\n  2. Sprint 42 (future)"),
        "{}",
        run.stderr
    );
    assert!(
        run.stderr.contains("  1. FAC-1402: Number the invoices"),
        "{}",
        run.stderr
    );
    assert!(
        run.stdout.ends_with("2 created, 0 skipped\n"),
        "{}",
        run.stdout
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_issue_outside_the_sprint_given_in_advance_stops_the_run() {
    let server = jira().await;
    let repo = initialised(&server);
    let before = repo.read(SOURCE);
    let run = exec(&repo, &["sprint=41", "issue=FAC-1402", "issue=FAC-9999"]);
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    assert!(
        run.stderr.contains(
            "FAC-9999 is not an issue of Sprint 41; choose among: FAC-1402, FAC-1410, FAC-1420"
        ),
        "{}",
        run.stderr
    );
    assert_eq!(repo.read(SOURCE), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sprint_of_another_board_given_in_advance_stops_the_run() {
    let server = MockServer::start().await;
    once("/rest/api/2/myself", json!({})).mount(&server).await;
    let sprints =
        json!({"isLast": true, "values": [{"id": 41, "name": "Sprint 41", "state": "active"}]});
    once("/rest/agile/1.0/board/12/sprint", sprints)
        .mount(&server)
        .await;
    let repo = initialised(&server);
    let run = exec(&repo, &["sprint=7"]);
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    assert!(
        run.stderr
            .contains("7 is not a sprint of board 12; choose one by its number: 41"),
        "{}",
        run.stderr
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_answer_identifier_is_a_warning_and_the_run_goes_on() {
    let server = jira().await;
    let repo = initialised(&server);
    let run = exec(&repo, &["sprint=41", "issue=FAC-1402", "jql=project = FAC"]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert!(
        run.stderr.contains("--answer jql: no Question of jira-ticket-import has this identifier; it asked: issue, sprint"),
        "{}",
        run.stderr
    );
    assert!(
        run.stdout.ends_with("1 created, 0 skipped\n"),
        "{}",
        run.stdout
    );
}

#[test]
fn a_missing_board_is_a_configuration_error() {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    let config = repo.read("rulelink.toml").expect("rulelink.toml");
    repo.write(
        "rulelink.toml",
        &format!("{config}\n[recipe.jira-ticket-import]\nurl = \"https://acme.atlassian.net\"\n"),
    );
    let run = repo.run_with(&["recipe", "exec", "jira-ticket-import"], TOKEN);
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    assert!(
        run.stderr
            .contains("missing `recipe.jira-ticket-import.board`"),
        "{}",
        run.stderr
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_issue_given_twice_is_read_once_and_an_empty_one_is_named() {
    let server = jira().await;
    let repo = initialised(&server);
    let run = exec(&repo, &["sprint=41", "issue=FAC-1402", "issue=FAC-1402"]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert!(
        run.stdout.ends_with("1 created, 0 skipped\n"),
        "{}",
        run.stdout
    );

    let server = jira().await;
    let repo = initialised(&server);
    let run = exec(&repo, &["sprint=41", "issue="]);
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    assert!(
        run.stderr
            .contains("an empty value is not an issue of Sprint 41"),
        "{}",
        run.stderr
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_board_jira_does_not_know_is_an_input_error_naming_the_setting() {
    let server = MockServer::start().await;
    once("/rest/api/2/myself", json!({})).mount(&server).await;
    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board/12/sprint"))
        .respond_with(ResponseTemplate::new(404).set_body_json(
            json!({"errorMessages": ["Board does not exist or you do not have permission to see it."]}),
        ))
        .mount(&server)
        .await;
    let repo = initialised(&server);
    let run = exec(&repo, &[]);
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    assert!(
        run.stderr
            .contains("`recipe.jira-ticket-import.board` = 12")
            && run.stderr.contains("Board does not exist"),
        "{}",
        run.stderr
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_board_without_sprints_is_said_and_nothing_is_imported() {
    let server = MockServer::start().await;
    once("/rest/api/2/myself", json!({})).mount(&server).await;
    once(
        "/rest/agile/1.0/board/12/sprint",
        json!({"isLast": true, "values": []}),
    )
    .mount(&server)
    .await;
    let repo = initialised(&server);
    let run = exec(&repo, &[]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("Board 12 has no sprint: nothing to import"),
        "{}",
        run.stderr
    );
    assert!(
        run.stdout.contains("0 created, 0 skipped"),
        "{}",
        run.stdout
    );
    assert_eq!(rules(&repo), Vec::<Value>::new());
}
