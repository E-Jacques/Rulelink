//! `rulelink recipe exec jira-import`: create `proposed` Rules from the Rules written in the
//! Jira issues a JQL query returns, against a fake Jira (Cloud and Data Center).

use rulelink_e2e::{Repo, Run};
use serde_json::{Value, json};
use wiremock::matchers::{any, body_partial_json, header_exists, method, path, query_param};
use wiremock::{Match, Mock, MockServer, ResponseTemplate};

const SOURCE: &str = "rules/rules.json";
const JQL: &str = "project = FAC AND labels = business-rule";
const CREDENTIALS: &[(&str, &str)] = &[
    ("RULELINK_JIRA_EMAIL", "you@acme.example"),
    ("RULELINK_JIRA_TOKEN", "secret-token"),
];

fn initialised(settings: &str) -> Repo {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    let config = repo.read("rulelink.toml").expect("rulelink.toml");
    repo.write("rulelink.toml", &format!("{config}\n{settings}"));
    repo
}

fn add(repo: &Repo, title: &str, statement: &str) {
    let run = repo.run(&["rules", "add", "--title", title, "--statement", statement]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
}

fn import(repo: &Repo, env: &[(&str, &str)]) -> Run {
    let answer = format!("jql={JQL}");
    repo.run_with(&["recipe", "exec", "jira-import", "--answer", &answer], env)
}

fn rules(repo: &Repo) -> Vec<Value> {
    let source: Value = serde_json::from_str(&repo.read(SOURCE).expect("source")).expect("json");
    source["rules"].as_array().cloned().unwrap_or_default()
}

/// Answers `body` to `verb route` when `matcher` also matches.
fn ok(verb: &str, route: &str, matcher: impl Match + 'static, body: Value) -> Mock {
    Mock::given(method(verb))
        .and(path(route.to_owned()))
        .and(matcher)
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
}

fn adf(lines: &[&str]) -> Value {
    let paragraphs: Vec<Value> = lines
        .iter()
        .map(|line| json!({"type": "paragraph", "content": [{"type": "text", "text": line}]}))
        .collect();
    json!({"type": "doc", "version": 1, "content": paragraphs})
}

fn issue(key: &str, description: &Value) -> Value {
    json!({"key": key, "fields": {"summary": format!("Summary of {key}"), "description": description}})
}

/// A Jira Cloud site, detected as such, holding the issues of the page example.
async fn cloud() -> MockServer {
    let server = MockServer::start().await;
    ok(
        "GET",
        "/rest/api/2/serverInfo",
        any(),
        json!({"deploymentType": "Cloud"}),
    )
    .mount(&server)
    .await;
    ok(
        "GET",
        "/rest/api/3/myself",
        header_exists("authorization"),
        json!({"accountId": "1"}),
    )
    .mount(&server)
    .await;
    let issues = json!({"issues": [
        issue("FAC-11", &adf(&[
            "Context of the change.",
            "RULE FACT_1 : An invoice is numbered without gaps",
            "RULE FACT_2 : A discount is capped at 30%",
        ])),
        issue("FAC-12", &adf(&["RULE FACT_3 : Every invoice has a number"])),
    ]});
    ok(
        "POST",
        "/rest/api/3/search/jql",
        body_partial_json(json!({"jql": JQL})),
        issues,
    )
    .mount(&server)
    .await;
    server
}

/// A Jira Data Center site holding one issue with three Rules in wiki markup.
async fn data_center() -> MockServer {
    let server = MockServer::start().await;
    ok("GET", "/rest/api/2/myself", any(), json!({"name": "you"}))
        .mount(&server)
        .await;
    let markup = "h2. Rules\r\n* RULE BR_1 : One\r\n* RULE BR_2 : Two\r\n* RULE BR_3 : Three";
    let page = json!({"startAt": 0, "maxResults": 50, "total": 1, "issues": [issue("FAC-7", &json!(markup))]});
    ok("GET", "/rest/api/2/search", query_param("jql", JQL), page)
        .mount(&server)
        .await;
    server
}

fn settings(server: &MockServer, extra: &str) -> String {
    format!("[recipe.jira-import]\nurl = \"{}\"\n{extra}", server.uri())
}

#[tokio::test(flavor = "multi_thread")]
async fn documented_example_creates_new_rules_and_skips_known_ones() {
    let server = cloud().await;
    let repo = initialised(&settings(&server, ""));
    add(&repo, "Invoice has a number", "Every invoice has a number");
    let run = import(&repo, CREDENTIALS);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert_eq!(
        run.stdout,
        "Created RULE-002 (proposed): An invoice is numbered without gaps\n\
         Created RULE-003 (proposed): A discount is capped at 30%\n\
         2 created, 1 skipped\n"
    );
    assert_eq!(
        run.stderr,
        "rulelink: warning: skipped FAC-12 (Every invoice has a number): same statement as RULE-001\n"
    );
    // Jira is only read: every request is a GET, but the search.
    for request in server.received_requests().await.unwrap_or_default() {
        let search = request.url.path() == "/rest/api/3/search/jql";
        assert!(
            request.method.as_str() == "GET" || search,
            "{} {}",
            request.method,
            request.url
        );
    }
    let rules = rules(&repo);
    assert_eq!(rules.len(), 3);
    assert_eq!(rules[1]["status"], "proposed");
    assert_eq!(rules[1]["statement"], "An invoice is numbered without gaps");
    assert_eq!(
        rules[1]["origin"],
        json!({"kind": "jira", "ref": "FAC-11", "url": format!("{}/browse/FAC-11", server.uri())})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn three_rules_of_one_data_center_issue_are_created_then_a_rerun_creates_nothing() {
    let server = data_center().await;
    let repo = initialised(&settings(&server, "edition = \"data-center\"\n"));
    let token = &CREDENTIALS[1..];
    let first = import(&repo, token);
    assert_eq!(first.code, 0, "stderr: {}", first.stderr);
    assert!(
        first.stdout.ends_with("3 created, 0 skipped\n"),
        "{}",
        first.stdout
    );
    let written = repo.read(SOURCE);
    let again = import(&repo, token);
    assert_eq!(again.code, 0, "stderr: {}", again.stderr);
    assert!(
        again.stdout.ends_with("0 created, 3 skipped\n"),
        "{}",
        again.stdout
    );
    assert_eq!(repo.read(SOURCE), written);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_custom_pattern_finds_the_rules() {
    let server = data_center().await;
    let pattern = r"pattern = '(?m)^RULE\s+\S+\s*:\s*(?P<title>\w+)$'";
    let repo = initialised(&settings(
        &server,
        &format!("edition = \"data-center\"\n{pattern}\n"),
    ));
    let run = import(&repo, &CREDENTIALS[1..]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert_eq!(rules(&repo).len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_credentials_stop_before_any_question_naming_the_variable() {
    let server = cloud().await;
    let repo = initialised(&settings(&server, ""));
    let run = repo.run_with(&["recipe", "exec", "jira-import"], &CREDENTIALS[..1]);
    assert_eq!(run.code, 4, "stderr: {}", run.stderr);
    assert!(run.stderr.contains("RULELINK_JIRA_TOKEN"), "{}", run.stderr);
    // Questions are asked on standard error.
    assert!(
        !run.stderr.contains("jql:"),
        "a Question was asked: {}",
        run.stderr
    );
    assert!(repo.read(SOURCE).is_some_and(|s| !s.contains("proposed")));
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_credentials_name_the_variable() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/2/myself"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let repo = initialised(&settings(&server, "edition = \"data-center\"\n"));
    let run = import(&repo, &CREDENTIALS[1..]);
    assert_eq!(run.code, 4, "stderr: {}", run.stderr);
    assert!(run.stderr.contains("RULELINK_JIRA_TOKEN"), "{}", run.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_query_jira_refuses_is_refused_with_jira_s_message() {
    let server = MockServer::start().await;
    ok("GET", "/rest/api/2/myself", any(), json!({}))
        .mount(&server)
        .await;
    let refusal =
        json!({"errorMessages": ["Error in the JQL Query: Expecting operator."], "errors": {}});
    Mock::given(method("GET"))
        .and(path("/rest/api/2/search"))
        .respond_with(ResponseTemplate::new(400).set_body_json(refusal))
        .mount(&server)
        .await;
    let repo = initialised(&settings(&server, "edition = \"data-center\"\n"));
    let run = repo.run_with(
        &["recipe", "exec", "jira-import", "--answer", "jql=project ="],
        &CREDENTIALS[1..],
    );
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    assert!(
        run.stderr
            .contains("Jira refused it: Error in the JQL Query: Expecting operator."),
        "{}",
        run.stderr
    );
}

#[test]
fn invalid_settings_list_every_problem() {
    let repo = initialised("[recipe.jira-import]\nedition = \"server\"\npatern = \"x\"\n");
    let run = import(&repo, CREDENTIALS);
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    for expected in [
        "recipe.jira-import.url",
        "recipe.jira-import.edition",
        "did you mean `recipe.jira-import.pattern`?",
    ] {
        assert!(run.stderr.contains(expected), "{expected}: {}", run.stderr);
    }
}

#[test]
fn a_pattern_without_a_title_group_is_refused() {
    let repo = initialised(
        "[recipe.jira-import]\nurl = \"https://acme.atlassian.net\"\npattern = 'RULE (?P<code>\\w+)'\n",
    );
    let run = import(&repo, CREDENTIALS);
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    assert!(run.stderr.contains("title"), "{}", run.stderr);
}

#[test]
fn settings_that_are_not_a_table_are_refused() {
    let repo = initialised("[recipe]\njira-import = 1\n");
    let run = import(&repo, CREDENTIALS);
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    assert!(
        run.stderr
            .contains("`recipe.jira-import` must be a section"),
        "{}",
        run.stderr
    );
}

#[test]
fn a_table_for_an_unknown_recipe_is_refused_with_a_suggestion() {
    let repo = initialised("[recipe.jira-imprt]\nurl = \"https://acme.atlassian.net\"\n");
    let run = repo.run(&["rules", "list"]);
    assert_eq!(run.code, 2, "stderr: {}", run.stderr);
    assert!(
        run.stderr.contains("did you mean `recipe.jira-import`?"),
        "{}",
        run.stderr
    );
}

#[test]
fn a_recipe_receives_only_its_own_table() {
    // `file-import` has no settings: the table of `jira-import` is not its business.
    let repo = initialised("[recipe.jira-import]\nunknown = 1\n");
    repo.write("proposals.json", r#"{"proposals": []}"#);
    let run = repo.run(&[
        "recipe",
        "exec",
        "file-import",
        "--answer",
        "path=proposals.json",
    ]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
}
