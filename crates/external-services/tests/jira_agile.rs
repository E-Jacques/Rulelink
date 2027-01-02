//! `jira_api` boards and sprints against a fake Jira (wiremock), on Cloud and Data Center.

use rulelink_external_services::jira_api::{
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

/// Board 12 has two closed sprints, a future one, the active one and one in a state this
/// version does not know, over three pages; the last has no `isLast`, so an empty page ends.
async fn board(server: &MockServer) {
    let route = "/rest/agile/1.0/board/12/sprint";
    let sprint =
        |id: u64, state: &str| json!({"id": id, "name": format!("Sprint {id}"), "state": state});
    let pages = [
        (
            "0",
            json!({"isLast": false, "values": [sprint(39, "closed"), sprint(40, "closed")]}),
        ),
        (
            "2",
            json!({"isLast": false, "values": [sprint(42, "future"), sprint(43, "archived")]}),
        ),
        ("4", json!({"values": [sprint(41, "active")]})),
        ("5", json!({"values": []})),
    ];
    for (start, body) in pages {
        page(server, route, start, body).await;
    }
}

/// Sprint 41 holds three issues, over two pages, with or without `total`.
async fn sprint(server: &MockServer, description: &Value, total: bool) {
    let route = "/rest/agile/1.0/sprint/41/issue";
    let issue = |key: &str| json!({"key": key, "fields": {"summary": format!("Summary of {key}"), "description": description}});
    let mut pages = vec![
        ("0", json!({"issues": [issue("FAC-1"), issue("FAC-2")]})),
        ("2", json!({"issues": [issue("FAC-3")]})),
        ("3", json!({"issues": []})),
    ];
    if total {
        for (_, body) in &mut pages {
            body["total"] = json!(3);
        }
        pages.pop();
    }
    for (start, body) in pages {
        page(server, route, start, body).await;
    }
}

fn sprint_of(id: u64, state: SprintState) -> Sprint {
    Sprint {
        id,
        name: format!("Sprint {id}"),
        state,
    }
}

async fn rejected(server: &MockServer, route: &str, status: u16, message: &str) {
    Mock::given(method("GET"))
        .and(path(route.to_owned()))
        .respond_with(
            ResponseTemplate::new(status)
                .set_body_json(json!({"errorMessages": [message], "errors": {}})),
        )
        .mount(server)
        .await;
}

#[tokio::test]
async fn sprints_are_read_page_by_page_active_first_and_recent_closed_first() {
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
                sprint_of(39, SprintState::Closed),
                sprint_of(43, SprintState::Other("archived".to_owned())),
            ]
        );
    }
}

#[tokio::test]
async fn the_issues_of_a_sprint_are_read_page_by_page_with_their_text() {
    let document = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "RULE BR-1 : Capped"}]}]});
    let markup = json!("h2. RULE BR-1 : Capped");
    let cases = [
        (EditionChoice::Cloud, markup.clone(), true),
        (EditionChoice::Cloud, document, false),
        (EditionChoice::DataCenter, markup, true),
    ];
    for (edition, description, total) in cases {
        let server = MockServer::start().await;
        sprint(&server, &description, total).await;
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

/// A board or sprint Jira refuses: edition, route, status, message.
const REFUSED: &[(EditionChoice, &str, u16, &str)] = &[
    (
        EditionChoice::Cloud,
        "/rest/agile/1.0/board/99/sprint",
        404,
        "Board does not exist or you do not have permission to see it.",
    ),
    (
        EditionChoice::DataCenter,
        "/rest/agile/1.0/board/99/sprint",
        404,
        "Board does not exist or you do not have permission to see it.",
    ),
    (
        EditionChoice::DataCenter,
        "/rest/agile/1.0/board/99/sprint",
        400,
        "The board does not support sprints",
    ),
    (
        EditionChoice::Cloud,
        "/rest/agile/1.0/board/99/sprint",
        403,
        "You do not have permission to view this board.",
    ),
    (
        EditionChoice::Cloud,
        "/rest/agile/1.0/sprint/99/issue",
        404,
        "Sprint with id 99 does not exist.",
    ),
];

#[tokio::test]
async fn a_refused_board_or_sprint_is_rejected_with_jira_s_message() {
    for &(edition, route, status, message) in REFUSED {
        let server = MockServer::start().await;
        rejected(&server, route, status, message).await;
        let jira = connected(&server, edition).await;
        let err = if route.contains("board") {
            jira.sprints(99).await.err()
        } else {
            jira.sprint_issues(99).await.err()
        };
        assert!(
            matches!(&err, Some(JiraError::Rejected { status: s, messages, .. })
                if *s == status && messages[0] == message),
            "{route} {status}: {err:?}"
        );
    }
}

#[tokio::test]
async fn a_server_that_ignores_start_at_does_not_loop_for_ever() {
    let server = MockServer::start().await;
    let same =
        json!({"isLast": false, "values": [{"id": 1, "name": "Sprint 1", "state": "active"}]});
    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board/12/sprint"))
        .respond_with(ResponseTemplate::new(200).set_body_json(same))
        .mount(&server)
        .await;
    let jira = connected(&server, EditionChoice::Cloud).await;
    let err = jira.sprints(12).await.err();
    assert!(
        matches!(err, Some(JiraError::InvalidResponse { .. })),
        "{err:?}"
    );
}
