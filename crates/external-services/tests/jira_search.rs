//! `jira_api` against a fake Jira (wiremock) answering with responses shaped like those of
//! Jira Cloud (REST v3) and Data Center (REST v2).

use rulelink_external_services::jira_api::{
    Edition, EditionChoice, JiraClient, JiraConfig, JiraError,
};
use serde_json::{Value, json};
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EMAIL: &str = "JIRA_TEST_EMAIL";
const TOKEN: &str = "JIRA_TEST_TOKEN";

fn env(name: &str) -> Option<String> {
    match name {
        EMAIL => Some("ada@example.com".to_owned()),
        TOKEN => Some("secret".to_owned()),
        _ => None,
    }
}

fn config(server: &MockServer, edition: EditionChoice) -> JiraConfig {
    let mut config = JiraConfig::new(server.uri(), EMAIL, TOKEN);
    config.edition = edition;
    config.page_size = 2;
    config
}

async fn answer(server: &MockServer, verb: &str, route: &str, body: Value) {
    Mock::given(method(verb))
        .and(path(route))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn server_info(server: &MockServer, deployment: &str) {
    let info = json!({"baseUrl": server.uri(), "version": "10.3.0", "deploymentType": deployment});
    answer(server, "GET", "/rest/api/2/serverInfo", info).await;
}

fn adf(paragraphs: &[&str]) -> Value {
    let content: Vec<Value> = paragraphs
        .iter()
        .map(|text| json!({"type": "paragraph", "content": [{"type": "text", "text": text}]}))
        .collect();
    json!({"type": "doc", "version": 1, "content": content})
}

/// Cloud: two pages through `nextPageToken`, one issue holding three Rules, one with an
/// unknown node.
async fn cloud(server: &MockServer) {
    server_info(server, "Cloud").await;
    let myself = json!({"accountId": "1"});
    answer(server, "GET", "/rest/api/3/myself", myself).await;
    let first = json!({"issues": [
        {"key": "FAC-1", "fields": {"summary": "Three rules", "description": adf(&[
            "RULE BR-1 : Discount is capped", "RULE BR-2 : Invoice has a number", "RULE BR-3 : Credit note cancels"
        ])}},
        {"key": "FAC-2", "fields": {"summary": "No description", "description": null}}
    ], "nextPageToken": "p2", "isLast": false});
    let second = json!({"issues": [
        {"key": "FAC-3", "fields": {"summary": "Unknown node", "description": {"type": "doc", "content": [
            {"type": "brandNewNode", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "RULE BR-4 : Kept"}]}]}
        ]}}}
    ], "isLast": true});
    Mock::given(method("POST"))
        .and(path("/rest/api/3/search/jql"))
        .and(body_partial_json(json!({"nextPageToken": "p2"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(second))
        .with_priority(1)
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/search/jql"))
        .and(body_partial_json(
            json!({"jql": "project = FAC", "maxResults": 2}),
        ))
        .and(header(
            "authorization",
            "Basic YWRhQGV4YW1wbGUuY29tOnNlY3JldA==",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(first))
        .with_priority(2)
        .mount(server)
        .await;
}

#[tokio::test]
async fn cloud_is_detected_and_every_page_is_read_as_plain_text() {
    let server = MockServer::start().await;
    cloud(&server).await;
    let jira = JiraClient::connect_with(config(&server, EditionChoice::Auto), env)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(jira.edition(), Edition::Cloud);
    let issues = jira
        .search("project = FAC")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let keys: Vec<&str> = issues.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["FAC-1", "FAC-2", "FAC-3"]);
    assert_eq!(
        issues[0].description,
        "RULE BR-1 : Discount is capped\nRULE BR-2 : Invoice has a number\nRULE BR-3 : Credit note cancels"
    );
    assert_eq!(issues[0].url, format!("{}/browse/FAC-1", server.uri()));
    assert_eq!(issues[1].description, "");
    assert_eq!(issues[2].description, "RULE BR-4 : Kept");
}

/// Data Center: `startAt` pagination, wiki markup, bearer token.
async fn data_center(server: &MockServer) {
    server_info(server, "Server").await;
    answer(server, "GET", "/rest/api/2/myself", json!({"name": "ada"})).await;
    let page = |start: &str, body: Value| {
        Mock::given(method("GET"))
            .and(path("/rest/api/2/search"))
            .and(query_param("startAt", start))
            .and(query_param("jql", "project = FAC"))
            .and(header("authorization", "Bearer secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
    };
    page("0", json!({"startAt": 0, "maxResults": 2, "total": 3, "issues": [
        {"key": "FAC-1", "fields": {"summary": "S1", "description": "h2. Rules\r\n* RULE BR-1 : *Discount* is capped"}},
        {"key": "FAC-2", "fields": {"summary": "S2", "description": null}}
    ]}))
    .mount(server)
    .await;
    page("2", json!({"startAt": 2, "maxResults": 2, "total": 3, "issues": [
        {"key": "FAC-3", "fields": {"summary": "S3", "description": "{code}\r\nRULE BR-2 : In code\r\n{code}"}}
    ]}))
    .mount(server)
    .await;
}

#[tokio::test]
async fn data_center_is_detected_and_read_page_by_page() {
    let server = MockServer::start().await;
    data_center(&server).await;
    let jira = JiraClient::connect_with(config(&server, EditionChoice::Auto), env)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(jira.edition(), Edition::DataCenter);
    let issues = jira
        .search("project = FAC")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let texts: Vec<&str> = issues.iter().map(|i| i.description.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Rules\nRULE BR-1 : Discount is capped",
            "",
            "RULE BR-2 : In code"
        ]
    );
}

#[tokio::test]
async fn a_forced_edition_does_not_ask_the_server() {
    let server = MockServer::start().await;
    answer(&server, "GET", "/rest/api/2/myself", json!({})).await;
    let jira = JiraClient::connect_with(config(&server, EditionChoice::DataCenter), env)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(jira.edition(), Edition::DataCenter);
    let asked = server.received_requests().await.unwrap_or_default();
    assert!(
        asked
            .iter()
            .all(|r| r.url.path() != "/rest/api/2/serverInfo")
    );
}

#[tokio::test]
async fn a_429_waits_for_retry_after_then_retries() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/2/myself"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    answer(&server, "GET", "/rest/api/2/myself", json!({})).await;
    let connected = JiraClient::connect_with(config(&server, EditionChoice::DataCenter), env).await;
    assert!(connected.is_ok(), "{connected:?}");
}

#[tokio::test]
async fn missing_or_refused_credentials_name_the_variable() {
    let server = MockServer::start().await;
    let missing = JiraClient::connect_with(config(&server, EditionChoice::Cloud), |name| {
        (name == TOKEN).then(|| "t".to_owned())
    })
    .await;
    assert!(
        matches!(missing, Err(JiraError::MissingCredentials { ref variable }) if variable == EMAIL),
        "{missing:?}"
    );
    Mock::given(method("GET"))
        .and(path("/rest/api/2/myself"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let refused = JiraClient::connect_with(config(&server, EditionChoice::DataCenter), env).await;
    let Err(err) = refused else {
        panic!("credentials were accepted");
    };
    assert!(matches!(
        err,
        JiraError::CredentialsRefused { status: 401, .. }
    ));
    assert!(err.to_string().contains(TOKEN), "{err}");
}

#[tokio::test]
async fn an_invalid_query_gives_jira_s_message() {
    let server = MockServer::start().await;
    answer(&server, "GET", "/rest/api/2/myself", json!({})).await;
    Mock::given(method("GET"))
        .and(path("/rest/api/2/search"))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            json!({"errorMessages": ["Error in the JQL Query: Expecting operator."], "errors": {}}),
        ))
        .mount(&server)
        .await;
    let jira = JiraClient::connect_with(config(&server, EditionChoice::DataCenter), env)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let err = jira.search("project FAC").await.err();
    assert!(
        matches!(&err, Some(JiraError::Rejected { status: 400, messages, .. })
            if messages == &["Error in the JQL Query: Expecting operator."]),
        "{err:?}"
    );
}

#[tokio::test]
async fn a_server_error_that_outlasts_the_retries_is_reported_after_retries_plus_one_requests() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/2/myself"))
        .respond_with(ResponseTemplate::new(503))
        .expect(2)
        .mount(&server)
        .await;
    let mut config = config(&server, EditionChoice::DataCenter);
    config.retries = 1;
    let failed = JiraClient::connect_with(config, env).await;
    assert!(
        matches!(failed, Err(JiraError::Rejected { status: 503, .. })),
        "{failed:?}"
    );
}

#[tokio::test]
async fn a_403_refuses_credentials_only_when_checking_them() {
    let server = MockServer::start().await;
    let forbidden = |route: &str| {
        Mock::given(method("GET"))
            .and(path(route.to_owned()))
            .respond_with(ResponseTemplate::new(403))
    };
    forbidden("/rest/api/2/myself").mount(&server).await;
    let refused = JiraClient::connect_with(config(&server, EditionChoice::DataCenter), env).await;
    assert!(
        matches!(
            refused,
            Err(JiraError::CredentialsRefused { status: 403, .. })
        ),
        "{refused:?}"
    );

    let server = MockServer::start().await;
    answer(&server, "GET", "/rest/api/2/myself", json!({})).await;
    forbidden("/rest/api/2/search").mount(&server).await;
    let jira = JiraClient::connect_with(config(&server, EditionChoice::DataCenter), env)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let err = jira.search("project = FAC").await.err();
    assert!(
        matches!(err, Some(JiraError::Rejected { status: 403, .. })),
        "{err:?}"
    );
}

#[tokio::test]
async fn a_page_token_sent_twice_stops_the_search() {
    let server = MockServer::start().await;
    answer(&server, "GET", "/rest/api/3/myself", json!({})).await;
    let page = json!({"issues": [], "nextPageToken": "same"});
    answer(&server, "POST", "/rest/api/3/search/jql", page).await;
    let jira = JiraClient::connect_with(config(&server, EditionChoice::Cloud), env)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let err = jira.search("project = FAC").await.err();
    assert!(
        matches!(err, Some(JiraError::InvalidResponse { .. })),
        "{err:?}"
    );
}
