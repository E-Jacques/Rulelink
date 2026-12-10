//! `jira_api` boards and sprints against a fake Jira (wiremock), on Cloud and Data Center.

use external_services::jira_api::{
    EditionChoice, JiraClient, JiraConfig, JiraError, Sprint, SprintState,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn env(name: &str) -> Option<String> {
    (!name.is_empty()).then(|| format!("value of {name}"))
}

async fn connected(server: &MockServer, edition: EditionChoice) -> JiraClient {
    let myself = if edition == EditionChoice::Cloud {
        "/rest/api/3/myself"
    } else {
        "/rest/api/2/myself"
    };
    Mock::given(method("GET"))
        .and(path(myself))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server)
        .await;
    let mut config = JiraConfig::new(server.uri(), "EMAIL", "TOKEN");
    config.edition = edition;
    config.page_size = 2;
    JiraClient::connect_with(config, env)
        .await
        .unwrap_or_else(|e| panic!("{e}"))
}

async fn page(server: &MockServer, route: &str, start: &str, body: Value) {
    Mock::given(method("GET"))
        .and(path(route.to_owned()))
        .and(query_param("startAt", start))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

/// Board 12 has a closed sprint, a future one and the active one, over two pages.
async fn board(server: &MockServer) {
    let route = "/rest/agile/1.0/board/12/sprint";
    page(
        server,
        route,
        "0",
        json!({"maxResults": 2, "startAt": 0, "isLast": false, "values": [
            {"id": 40, "name": "Sprint 40", "state": "closed"},
            {"id": 42, "name": "Sprint 42", "state": "future"}
        ]}),
    )
    .await;
    page(
        server,
        route,
        "2",
        json!({"maxResults": 2, "startAt": 2, "isLast": true, "values": [
            {"id": 41, "name": "Sprint 41", "state": "active"}
        ]}),
    )
    .await;
}

/// Sprint 41 holds three issues, over two pages.
async fn sprint(server: &MockServer, description: &Value) {
    let route = "/rest/agile/1.0/sprint/41/issue";
    let issue = |key: &str| json!({"key": key, "fields": {"summary": format!("Summary of {key}"), "description": description}});
    page(server, route, "0", json!({"startAt": 0, "maxResults": 2, "total": 3, "issues": [issue("FAC-1"), issue("FAC-2")]})).await;
    page(
        server,
        route,
        "2",
        json!({"startAt": 2, "maxResults": 2, "total": 3, "issues": [issue("FAC-3")]}),
    )
    .await;
}

fn sprint_of(id: u64, state: SprintState) -> Sprint {
    Sprint {
        id,
        name: format!("Sprint {id}"),
        state,
    }
}

#[tokio::test]
async fn sprints_are_read_page_by_page_active_first() {
    for edition in [EditionChoice::Cloud, EditionChoice::DataCenter] {
        let server = MockServer::start().await;
        board(&server).await;
        let jira = connected(&server, edition).await;
        let sprints = jira.sprints(12).await.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            sprints,
            [
                sprint_of(41, SprintState::Active),
                sprint_of(42, SprintState::Future),
                sprint_of(40, SprintState::Closed),
            ]
        );
    }
}

#[tokio::test]
async fn the_issues_of_a_sprint_are_read_page_by_page_with_their_text() {
    let cloud_text = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "RULE BR-1 : Capped"}]}]});
    for (edition, description) in [
        (EditionChoice::Cloud, cloud_text),
        (EditionChoice::DataCenter, json!("h2. RULE BR-1 : Capped")),
    ] {
        let server = MockServer::start().await;
        sprint(&server, &description).await;
        let jira = connected(&server, edition).await;
        let issues = jira
            .sprint_issues(41)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let keys: Vec<&str> = issues.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["FAC-1", "FAC-2", "FAC-3"]);
        assert_eq!(issues[0].summary, "Summary of FAC-1");
        assert_eq!(issues[0].url, format!("{}/browse/FAC-1", server.uri()));
        assert_eq!(issues[2].description, "RULE BR-1 : Capped");
    }
}

#[tokio::test]
async fn an_unknown_board_is_rejected_with_jira_s_message() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board/99/sprint"))
        .respond_with(ResponseTemplate::new(404).set_body_json(
            json!({"errorMessages": ["Board does not exist or you do not have permission to see it."], "errors": {}}),
        ))
        .mount(&server)
        .await;
    let jira = connected(&server, EditionChoice::DataCenter).await;
    let err = jira.sprints(99).await.err();
    assert!(
        matches!(&err, Some(JiraError::Rejected { status: 404, messages, .. })
            if messages[0].starts_with("Board does not exist")),
        "{err:?}"
    );
}
