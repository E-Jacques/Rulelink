//! A CI job that authenticates to a Remote with its own identity token, and no stored secret:
//! on GitHub Actions, with a fake issuer, and with `RULELINK_ID_TOKEN` elsewhere.

#[path = "support/fake_remote.rs"]
mod fake_remote;

use fake_remote::{FakeRemote, RemoteRepo, TOKEN, identity_token};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const REPOSITORY: &str = "acme/shop";

/// A Remote that exchanges the identity of the jobs of [`REPOSITORY`].
async fn trusting_remote() -> FakeRemote {
    let remote = FakeRemote::start().await;
    let exchange = format!("{}/oauth/token", remote.url());
    remote.with(|b| {
        b.discovery = json!({"contract": 1, "oidc": {"token_exchange": exchange}});
        b.trusted_repository = Some(REPOSITORY.to_owned());
    });
    remote
}

/// The identity provider of GitHub Actions: it issues a token for the audience asked for, to a
/// job of `repository` that shows its request token.
async fn github(repository: &'static str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .and(query_param("api-version", "2.0"))
        .and(header("authorization", "Bearer request-token"))
        .respond_with(move |request: &Request| {
            let audience = request
                .url
                .query_pairs()
                .find(|(key, _)| key == "audience")
                .map(|(_, value)| value.into_owned());
            let token = identity_token(&json!({"aud": audience, "repository": repository}));
            ResponseTemplate::new(200).set_body_json(json!({"count": 1, "value": token}))
        })
        .mount(&server)
        .await;
    server
}

/// What GitHub sets in a job with `id-token: write`.
fn job(github: &MockServer) -> [(&'static str, String); 2] {
    [
        (
            "ACTIONS_ID_TOKEN_REQUEST_URL",
            format!("{}/token?api-version=2.0", github.uri()),
        ),
        ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "request-token".to_owned()),
    ]
}

/// `RULELINK_ID_TOKEN` for `audience`, as a job of [`REPOSITORY`] gets it.
fn id_token(audience: &Value) -> (&'static str, String) {
    let claims = json!({"aud": audience, "repository": REPOSITORY});
    ("RULELINK_ID_TOKEN", identity_token(&claims))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_github_actions_job_authenticates_without_a_stored_secret() {
    let (remote, github) = (trusting_remote().await, github(REPOSITORY).await);
    let repo = RemoteRepo::new(&remote);

    let run = repo.run_env(&["check", "--verbose"], &job(&github));
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(
        run.stderr.contains("the identity of this CI job"),
        "{}",
        run.stderr
    );
    assert_eq!(remote.results().len(), 1);
    // The Remote sees only its own token as credentials, and GitHub's request token never.
    let seen = remote.authorizations().await;
    assert!(
        !seen.is_empty() && seen.iter().all(|a| *a == format!("Bearer {TOKEN}")),
        "{seen:?}"
    );
    // The token is for this command: nothing of it is kept.
    assert!(
        !repo.cache_files().iter().any(|f| f.contains("session")),
        "{:?}",
        repo.cache_files()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_the_remote_does_not_trust_is_told_why() {
    let (remote, github) = (trusting_remote().await, github("evil/fork").await);
    let repo = RemoteRepo::new(&remote);
    let run = repo.run_env(&["rules", "list"], &job(&github));
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(
        run.stderr.contains("This repository may not use payments."),
        "{}",
        run.stderr
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_variable_wins_over_the_identity_of_the_job() {
    let (remote, github) = (trusting_remote().await, github(REPOSITORY).await);
    let repo = RemoteRepo::new(&remote);
    let variables = [repo.token(), job(&github)].concat();
    let run = repo.run_env(&["rules", "list"], &variables);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(
        github.received_requests().await.unwrap_or_default().len(),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn another_ci_gives_its_identity_token_in_a_variable() {
    let remote = trusting_remote().await;
    let repo = RemoteRepo::new(&remote);
    let run = repo.run_env(&["rules", "list"], &[id_token(&json!(remote.url()))]);
    assert_eq!(run.code, 0, "{}", run.stderr);
}

/// A branch may point `[remote]` at its own server, which offers an exchange: the token of the
/// real Remote must not reach it.
#[tokio::test(flavor = "multi_thread")]
async fn an_identity_token_for_another_remote_is_never_sent() {
    let hostile = trusting_remote().await;
    let repo = RemoteRepo::new(&hostile);
    for audience in [
        json!("https://rules.acme.io"),
        json!([hostile.url(), "https://rules.acme.io"]),
    ] {
        let run = repo.run_env(&["rules", "list"], &[id_token(&audience)]);
        assert_eq!(run.code, 2, "{}", run.stderr);
        assert!(run.stderr.contains("RULELINK_ID_TOKEN"), "{}", run.stderr);
        assert!(run.stderr.contains(&hostile.url()), "{}", run.stderr);
    }
    let received = hostile.requests().await;
    assert!(
        received.iter().all(|r| r == "GET /.well-known/rulelink"),
        "{received:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_exchange_on_another_host_receives_nothing() {
    let (remote, elsewhere) = (trusting_remote().await, trusting_remote().await);
    let exchange = format!("{}/oauth/token", elsewhere.url());
    remote.with(|b| b.discovery["oidc"]["token_exchange"] = json!(exchange));
    let github = github(REPOSITORY).await;
    let repo = RemoteRepo::new(&remote);
    let run = repo.run_env(&["rules", "list"], &job(&github));
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains(&exchange), "{}", run.stderr);
    assert_eq!(elsewhere.requests().await, Vec::<String>::new());
}
