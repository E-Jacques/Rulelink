//! `rulelink lsp`: the language server, through the built binary and a test editor.

#[path = "support/lsp_client.rs"]
mod lsp_client;

use lsp_client::{Server, folder, uri};
use rulelink_e2e::Repo;
use serde_json::{Value, json};

/// The error of the protocol for a request sent before the handshake is over.
const SERVER_NOT_INITIALIZED: i64 = -32002;
/// The error of the protocol for a request that comes at the wrong time.
const INVALID_REQUEST: i64 = -32600;
/// `MessageType.Error` of the protocol.
const ERROR: i64 = 1;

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

#[test]
fn a_remote_that_cannot_be_read_is_shown() {
    let repo = Repo::new();
    // Nothing listens on port 1, and there is no state from an earlier run.
    let config =
        "version = 1\n\n[remote]\nurl = \"https://127.0.0.1:1\"\ntenant = \"t\"\nproject = \"p\"\n";
    repo.write("rulelink.toml", config);
    let home = repo.path().join("home").display().to_string();
    let mut server = Server::start(&[
        ("HOME", home.clone()),
        ("XDG_CACHE_HOME", home.clone()),
        ("LOCALAPPDATA", home),
        ("RULELINK_SESSION_STORE", "file".to_owned()),
        ("RULELINK_TOKEN", "token".to_owned()),
        ("RULELINK_TOKEN_URL", "https://127.0.0.1:1".to_owned()),
    ]);
    server.handshake(&[repo.path()], &Value::Null);
    let shown = server.next_notification("window/showMessage");
    assert_eq!(shown["type"], ERROR);
    assert!(text(&shown).contains("127.0.0.1:1"), "{shown}");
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
