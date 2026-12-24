//! `rulelink lsp`: the language server, through the built binary and a test editor.

#[path = "support/fake_remote.rs"]
mod fake_remote;
#[path = "support/lsp_client.rs"]
mod lsp_client;

use fake_remote::{FakeRemote, RemoteRepo};
use lsp_client::{Server, folder, uri};
use rulelink_e2e::Repo;
use serde_json::{Value, json};

/// The error of the protocol for a request sent before the handshake is over.
const SERVER_NOT_INITIALIZED: i64 = -32002;
/// The error of the protocol for a request that comes at the wrong time.
const INVALID_REQUEST: i64 = -32600;
/// `MessageType.Error` of the protocol.
const ERROR: i64 = 1;
/// `MessageType.Warning` of the protocol.
const WARNING: i64 = 2;

fn initialised() -> Repo {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    repo
}

fn text(params: &Value) -> &str {
    params["message"].as_str().expect("a message")
}

#[test]
fn an_editor_opens_a_project_edits_a_document_and_leaves() {
    let repo = initialised();
    let mut server = Server::start(&[]);
    let answer = server.handshake(&[repo.path()], &Value::Null);
    let capabilities = &answer["result"]["capabilities"];
    assert_eq!(
        capabilities["textDocumentSync"],
        json!({ "openClose": true, "change": 2 })
    );
    assert_eq!(
        capabilities["workspace"]["workspaceFolders"]["supported"],
        true
    );
    assert_eq!(answer["result"]["serverInfo"]["name"], "rulelink");

    let log = server.next_notification("window/logMessage");
    assert!(text(&log).ends_with("project open, Rules: 0"), "{log}");

    let document = uri(&repo.path().join("a.rs"));
    server.notify(
        "textDocument/didOpen",
        &json!({ "textDocument": { "uri": document, "languageId": "rust", "version": 1, "text": "// 🦀\n" } }),
    );
    server.notify(
        "textDocument/didChange",
        &json!({ "textDocument": { "uri": document, "version": 2 }, "contentChanges": [
            { "range": { "start": { "line": 0, "character": 5 }, "end": { "line": 9, "character": 0 } }, "text": "!" }
        ] }),
    );
    // Not one the server announced: it is ignored.
    server.notify(
        "textDocument/didSave",
        &json!({ "textDocument": { "uri": document } }),
    );
    server.notify(
        "textDocument/didClose",
        &json!({ "textDocument": { "uri": document } }),
    );

    assert_eq!(
        server.request("shutdown", &Value::Null)["result"],
        Value::Null
    );
    server.notify("exit", &Value::Null);
    // The editor keeps the input open: the server leaves all the same.
    assert_eq!(server.exit_code(), Some(0));
}

#[test]
fn requests_are_refused_before_the_handshake_and_after_shutdown() {
    let mut server = Server::start(&[]);
    let early = server.request("textDocument/hover", &json!({}));
    assert_eq!(early["error"]["code"], SERVER_NOT_INITIALIZED);
    server.handshake(&[], &Value::Null);
    server.request("shutdown", &Value::Null);
    let late = server.request("textDocument/hover", &json!({}));
    assert_eq!(late["error"]["code"], INVALID_REQUEST);
}

#[test]
fn the_server_stops_at_the_end_of_its_input() {
    let mut server = Server::ready(&[]);
    server.hang_up();
    assert_eq!(server.exit_code(), Some(0));
}

#[test]
fn the_server_stops_when_the_editor_dies() {
    // Any process will do as the editor: this one waits until it is killed.
    let mut editor = Server::start(&[]);
    let mut server = Server::start(&[]);
    server.handshake(&[], &json!(editor.id()));
    editor.kill();
    assert_eq!(server.exit_code(), Some(0));
}

#[test]
fn an_invalid_configuration_is_shown_and_the_other_folders_work() {
    let (broken, healthy) = (initialised(), initialised());
    broken.write("rulelink.toml", "version = 1\n\n[check]\nbogus = 3\n");
    let mut server = Server::ready(&[broken.path()]);
    let shown = server.next_notification("window/showMessage");
    assert_eq!(shown["type"], ERROR);
    assert!(text(&shown).contains("check.bogus"), "{shown}");
    let name = broken.path().file_name().expect("a name").to_string_lossy();
    assert!(text(&shown).contains(&*name), "{shown}");

    server.notify(
        "workspace/didChangeWorkspaceFolders",
        &json!({ "event": { "added": [folder(healthy.path())], "removed": [] } }),
    );
    let log = server.next_notification("window/logMessage");
    assert!(text(&log).ends_with("project open, Rules: 0"), "{log}");
}

#[test]
fn a_rules_file_that_cannot_be_used_is_shown() {
    for (content, reason) in [
        ("not json", "rules.json"),
        (r#"{"format":1,"rules":3}"#, "rules"),
    ] {
        let repo = initialised();
        repo.write("rules/rules.json", content);
        let shown = Server::ready(&[repo.path()]).next_notification("window/showMessage");
        assert_eq!(shown["type"], ERROR);
        assert!(text(&shown).contains(reason), "{shown}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_remote_is_contacted_only_once_somebody_chose_to_use_it() {
    let remote = FakeRemote::start().await;
    let project = RemoteRepo::new(&remote);

    let mut server = Server::start(&project.env(&[]));
    server.handshake(&[project.repo.path()], &Value::Null);
    let shown = server.next_notification("window/showMessage");
    assert_eq!(shown["type"], ERROR);
    assert!(text(&shown).contains("rulelink doctor"), "{shown}");
    assert_eq!(remote.requests().await, Vec::<String>::new());

    // What the message advises is enough, even without credentials for the editor.
    assert_eq!(project.run(&["doctor"]).code, 0);
    let mut server = Server::start(&project.env(&[]));
    server.handshake(&[project.repo.path()], &Value::Null);
    let shown = server.next_notification("window/showMessage");
    assert_eq!(shown["type"], ERROR);
    assert!(text(&shown).contains("needs credentials"), "{shown}");
    assert!(text(&shown).contains(&remote.url()), "{shown}");

    // Gone: the state kept on this machine is used, with a warning.
    drop(remote);
    let mut server = Server::start(&project.env(&[]));
    server.handshake(&[project.repo.path()], &Value::Null);
    let shown = server.next_notification("window/showMessage");
    assert_eq!(shown["type"], WARNING);
    let log = server.next_notification("window/logMessage");
    assert!(text(&log).ends_with("project open, Rules: 1"), "{log}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_given_for_a_remote_is_enough_to_use_it() {
    let remote = FakeRemote::start().await;
    let project = RemoteRepo::new(&remote);
    let mut server = Server::start(&project.env(&project.token()));
    server.handshake(&[project.repo.path()], &Value::Null);
    let log = server.next_notification("window/logMessage");
    assert!(text(&log).ends_with("project open, Rules: 1"), "{log}");
}

#[test]
fn every_folder_of_the_workspace_is_opened() {
    let (first, second) = (initialised(), initialised());
    let mut server = Server::ready(&[first.path(), second.path()]);
    // In any order.
    let logs = [(); 2].map(|()| server.next_notification("window/logMessage"));
    for repo in [first, second] {
        let name = repo.path().file_name().expect("a name").to_string_lossy();
        assert!(
            logs.iter().any(|log| text(log).contains(&*name)),
            "{logs:?}"
        );
    }
}

#[test]
fn a_message_that_cannot_be_read_does_not_stop_the_server() {
    let mut server = Server::ready(&[]);
    let document = json!({ "uri": "not a uri", "languageId": "x", "version": 1, "text": "" });
    server.notify("textDocument/didOpen", &json!({ "textDocument": document }));
    let log = server.next_notification("window/logMessage");
    assert!(text(&log).contains("textDocument/didOpen"), "{log}");
    server.request("shutdown", &Value::Null);
}

#[test]
fn a_folder_without_a_project_is_only_logged() {
    let repo = Repo::new();
    let log = Server::ready(&[repo.path()]).next_notification("window/logMessage");
    assert!(text(&log).ends_with("no rulelink.toml, ignored"), "{log}");
}

#[test]
fn an_editor_that_knows_one_folder_names_it_as_the_root() {
    let repo = initialised();
    let mut server = Server::start(&[]);
    let root = json!({ "processId": null, "capabilities": {}, "rootUri": uri(repo.path()) });
    server.request("initialize", &root);
    server.notify("initialized", &json!({}));
    let log = server.next_notification("window/logMessage");
    assert!(text(&log).contains("project open"), "{log}");
}

#[test]
fn an_answer_is_whole_when_the_input_closes_after_the_request() {
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"capabilities":{}}}"#;
    let input = format!("Content-Length: {}\r\n\r\n{body}", body.len());
    let run = Repo::new().run_with_input(&["lsp"], &[], &input);
    assert_eq!(run.code, 0);
    let (header, answer) = run.stdout.split_once("\r\n\r\n").expect("a message");
    assert_eq!(header, format!("Content-Length: {}", answer.len()));
}

#[test]
fn an_editor_that_writes_a_lot_before_reading_gets_every_message() {
    /// Enough to fill the pipes both ways.
    const MESSAGES: usize = 5000;
    let body = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{}}"#;
    let input = format!("Content-Length: {}\r\n\r\n{body}", body.len()).repeat(MESSAGES);
    let run = Repo::new().run_with_input(&["lsp"], &[], &input);
    assert_eq!(run.code, 0);
    assert_eq!(run.stdout.matches("Content-Length").count(), MESSAGES);
}

/// Runs the server with an output on a full disk; the error output too if `silent`.
#[cfg(target_os = "linux")]
fn run_on_a_full_disk(silent: bool) -> std::process::Output {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let full = || {
        let device = std::fs::File::options().write(true).open("/dev/full");
        Stdio::from(device.expect("a device that is always full"))
    };
    let mut server = Command::new(rulelink_e2e::rulelink_bin())
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(full())
        .stderr(if silent { full() } else { Stdio::piped() })
        .spawn()
        .expect("the server starts");
    let body = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{}}"#;
    let message = format!("Content-Length: {}\r\n\r\n{body}", body.len());
    let mut input = server.stdin.take().expect("an input");
    input
        .write_all(message.as_bytes())
        .expect("the server reads");
    drop(input);
    server.wait_with_output().expect("the server ends")
}

#[test]
#[cfg(target_os = "linux")]
fn an_output_that_cannot_be_written_is_an_error() {
    let output = run_on_a_full_disk(false);
    assert_eq!(output.status.code(), Some(10));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("exchange with the editor failed"),
        "{stderr}"
    );
    assert_eq!(run_on_a_full_disk(true).status.code(), Some(10));
}

#[test]
fn what_is_not_the_protocol_is_an_error() {
    let run = Repo::new().run_with_input(&["lsp"], &[], "hello\n");
    assert_eq!((run.code, run.stdout.as_str()), (10, ""));
    assert!(run.stderr.contains("hello"), "{}", run.stderr);
}

#[test]
fn an_argument_is_refused_as_for_any_command() {
    let run = Repo::new().run(&["lsp", "--bogus"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(run.stderr.contains("--bogus"), "{}", run.stderr);
}
