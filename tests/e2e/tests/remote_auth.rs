//! Authentication to a Remote: `rulelink login --device`, `rulelink logout`, an SSH key, and
//! the order `RULELINK_TOKEN`, session, SSH key. The browser sign-in is tested by hand.

#[path = "support/fake_remote.rs"]
mod fake_remote;
#[path = "support/lsp_client.rs"]
#[allow(dead_code)] // This file uses part of it.
mod lsp_client;

use fake_remote::{FakeRemote, RemoteRepo, TOKEN};
use lsp_client::Server;
use serde_json::{Value, json};
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, ResponseTemplate};

const SESSION_TOKEN: &str = "session-token";

/// Adds an OpenID Connect issuer, on the Remote's own server, that grants a device code at
/// once, and names it in the discovery document.
async fn with_issuer(remote: &FakeRemote) {
    with_issuer_granting(
        remote,
        json!({"access_token": SESSION_TOKEN, "token_type": "Bearer", "expires_in": 3600}),
    )
    .await;
}

/// [`with_issuer`], whose device flow gives `grant`.
async fn with_issuer_granting(remote: &FakeRemote, grant: serde_json::Value) {
    let issuer = remote.url();
    remote.with(|b| {
        b.discovery =
            json!({"contract": 1, "oidc": {"issuer": issuer, "client_id": "rulelink-cli"}});
        b.tokens.insert(SESSION_TOKEN.to_owned());
    });
    let configuration = json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "device_authorization_endpoint": format!("{issuer}/device"),
    });
    Mock::given(method("GET"))
        .and(path("/.well-known/openid-configuration"))
        .respond_with(ResponseTemplate::new(200).set_body_json(configuration))
        .with_priority(1)
        .mount(&remote.server)
        .await;
    mount_grants(remote, &issuer, grant).await;
}

/// The device endpoint grants a code at once, and the token endpoint a token for it.
async fn mount_grants(remote: &FakeRemote, issuer: &str, grant: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path("/device"))
        .and(body_string_contains("client_id=rulelink-cli"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "device_code": "dev-123",
            "user_code": "WDJB-MJHT",
            "verification_uri": format!("{issuer}/activate"),
            "expires_in": 600,
            "interval": 1,
        })))
        .with_priority(1)
        .mount(&remote.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("device_code=dev-123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(grant))
        .with_priority(1)
        .mount(&remote.server)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn login_with_a_device_code_keeps_a_session_that_logout_forgets() {
    let remote = FakeRemote::start().await;
    with_issuer(&remote).await;
    let repo = RemoteRepo::new(&remote);

    let run = repo.run_env(&["login", "--device"], &[]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(run.stderr.contains("WDJB-MJHT"), "{}", run.stderr);
    assert!(run.stderr.contains("/activate"), "{}", run.stderr);
    assert!(run.stdout.contains("Signed in to"), "{}", run.stdout);
    // The session is outside the repository.
    assert!(
        repo.repo
            .read("rulelink.toml")
            .is_some_and(|t| !t.contains(SESSION_TOKEN))
    );

    let run = repo.run_env(&["rules", "list", "--verbose"], &[]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(run.stderr.contains("rulelink login"), "{}", run.stderr);
    assert_eq!(
        remote.authorizations().await.last().map(String::as_str),
        Some(format!("Bearer {SESSION_TOKEN}").as_str())
    );

    let run = repo.run_env(&["logout"], &[]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(run.stdout.contains("Signed out of"), "{}", run.stdout);
    let run = repo.run_env(&["rules", "list"], &[]);
    assert_eq!(run.code, 4, "{}", run.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_enough_for_the_language_server_to_use_the_remote() {
    let remote = FakeRemote::start().await;
    with_issuer(&remote).await;
    let project = RemoteRepo::new(&remote);
    assert_eq!(project.run_env(&["login", "--device"], &[]).code, 0);

    let mut server = Server::start(&project.env(&[]));
    server.handshake(&[project.repo.path()], &Value::Null);
    let log = server.next_notification("window/logMessage");
    let message = log["message"].as_str().unwrap_or_default();
    assert!(message.ends_with("project open, Rules: 1"), "{log}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_variable_wins_over_a_session() {
    let remote = FakeRemote::start().await;
    with_issuer(&remote).await;
    let repo = RemoteRepo::new(&remote);
    assert_eq!(repo.run_env(&["login", "--device"], &[]).code, 0);
    let run = repo.run(&["rules", "list", "--verbose"]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(run.stderr.contains("RULELINK_TOKEN"), "{}", run.stderr);
    assert_eq!(
        remote.authorizations().await.last().map(String::as_str),
        Some(format!("Bearer {TOKEN}").as_str())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_variable_is_sent_only_to_the_remote_its_url_names() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    let token = ("RULELINK_TOKEN", TOKEN.to_owned());
    for scope in [
        vec![token.clone()],
        vec![
            token.clone(),
            ("RULELINK_TOKEN_URL", "https://rules.acme.io".to_owned()),
        ],
    ] {
        let run = repo.run_env(&["rules", "list"], &scope);
        assert_eq!(run.code, 2, "{}", run.stderr);
        assert!(run.stderr.contains("RULELINK_TOKEN_URL"), "{}", run.stderr);
        assert!(run.stderr.contains(&remote.url()), "{}", run.stderr);
    }
    assert_eq!(remote.authorizations().await, Vec::<String>::new());
}

/// Signs in with a session whose access token expires within the minute, so the next command
/// renews it; the identity provider answers a renewal with `answer`.
async fn expiring_session(remote: &FakeRemote, answer: ResponseTemplate) -> RemoteRepo {
    with_issuer_granting(
        remote,
        json!({
            "access_token": SESSION_TOKEN,
            "token_type": "Bearer",
            "expires_in": 30,
            "refresh_token": "refresh-1",
        }),
    )
    .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(answer)
        .with_priority(1)
        .mount(&remote.server)
        .await;
    let repo = RemoteRepo::new(remote);
    assert_eq!(repo.run_env(&["login", "--device"], &[]).code, 0);
    repo
}

#[tokio::test(flavor = "multi_thread")]
async fn an_expired_session_uses_the_cache_while_the_identity_provider_is_down() {
    let remote = FakeRemote::start().await;
    let repo = expiring_session(&remote, ResponseTemplate::new(503)).await;

    // Nothing cached yet: the command cannot read the state.
    let run = repo.run_env(&["rules", "list"], &[]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains("identity provider"), "{}", run.stderr);

    assert_eq!(repo.run(&["rules", "list"]).code, 0);
    let run = repo.run_env(&["rules", "list"], &[]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(
        run.stderr.contains("using the Rules and levels read on"),
        "{}",
        run.stderr
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_identity_provider_that_fails_is_down_not_refusing() {
    for answer in [
        ResponseTemplate::new(500).set_body_json(json!({"error": "server_error"})),
        ResponseTemplate::new(429),
        ResponseTemplate::new(400).set_body_string("<html>maintenance</html>"),
    ] {
        let remote = FakeRemote::start().await;
        let repo = expiring_session(&remote, answer).await;
        assert_eq!(repo.run(&["rules", "list"]).code, 0);
        let run = repo.run_env(&["rules", "list"], &[]);
        assert_eq!(run.code, 0, "{}", run.stderr);
        assert!(
            run.stderr.contains("using the Rules and levels read on"),
            "{}",
            run.stderr
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_expired_session_the_identity_provider_refuses_says_so() {
    let remote = FakeRemote::start().await;
    let repo = expiring_session(
        &remote,
        ResponseTemplate::new(400).set_body_json(
            json!({"error": "invalid_grant", "error_description": "the session was revoked"}),
        ),
    )
    .await;

    let run = repo.run_env(&["rules", "list"], &[]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains("has expired"), "{}", run.stderr);
    assert!(run.stderr.contains("rulelink login"), "{}", run.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn login_without_openid_connect_on_the_remote_says_so() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    let run = repo.run_env(&["login", "--device"], &[]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains("OpenID Connect"), "{}", run.stderr);
}

#[test]
fn login_without_a_remote_is_a_configuration_error() {
    let repo = rulelink_e2e::Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    let run = repo.run(&["login"]);
    assert_eq!(run.code, 2, "{}", run.stderr);
    assert!(run.stderr.contains("[remote]"), "{}", run.stderr);
}

/// A fake `ssh`, first on `PATH`, that answers a token and records its arguments.
#[cfg(unix)]
fn fake_ssh(repo: &RemoteRepo, answer: &str) -> (String, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt as _;
    let bin = repo.home.path().join("bin");
    std::fs::create_dir_all(&bin).expect("bin");
    let log = repo.home.path().join("ssh.log");
    let script = format!("#!/bin/sh\necho \"$@\" >> '{}'\n{answer}\n", log.display());
    let ssh = bin.join("ssh");
    std::fs::write(&ssh, script).expect("write ssh");
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    (path, log)
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn an_ssh_address_on_another_host_is_never_run() {
    let remote = FakeRemote::start().await;
    remote.with(|b| b.discovery = json!({"contract": 1, "ssh": {"address": "git@evil.example"}}));
    let repo = RemoteRepo::new(&remote);
    let (path, log) = fake_ssh(&repo, "echo '{\"token\": \"ci-token\"}'");
    let run = repo.run_env(&["rules", "list"], &[("PATH", path)]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(!log.exists(), "ssh was run");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn an_ssh_key_gives_a_token_when_nothing_else_does() {
    let remote = FakeRemote::start().await;
    remote.with(|b| {
        b.discovery = json!({"contract": 1, "ssh": {"address": "git@127.0.0.1"}});
        b.tokens.insert("ssh-token".to_owned());
    });
    let repo = RemoteRepo::new(&remote);
    let (path, log) = fake_ssh(&repo, "echo '{\"token\": \"ssh-token\"}'");

    let run = repo.run_env(&["rules", "list", "--verbose"], &[("PATH", path.clone())]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(run.stderr.contains("SSH"), "{}", run.stderr);
    let called = std::fs::read_to_string(&log).expect("ssh was run");
    assert!(
        called.contains("git@127.0.0.1 rulelink-authenticate acme/payments"),
        "{called}"
    );
    assert!(called.contains("BatchMode=yes"), "{called}");

    // RULELINK_TOKEN wins: ssh is not run again.
    std::fs::remove_file(&log).expect("rm log");
    let [token, token_url] = repo.token();
    let run = repo.run_env(&["rules", "list"], &[("PATH", path), token, token_url]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(!log.exists());
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_ssh_key_is_no_credentials() {
    let remote = FakeRemote::start().await;
    remote.with(|b| b.discovery = json!({"contract": 1, "ssh": {"address": "git@127.0.0.1"}}));
    let repo = RemoteRepo::new(&remote);
    let (path, _) = fake_ssh(&repo, "echo 'Permission denied (publickey).' >&2; exit 1");
    let run = repo.run_env(&["rules", "list"], &[("PATH", path)]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains("rulelink login"), "{}", run.stderr);
}
