//! `rulelink lsp`: the text of the cited Rules, by hover and inlay hints.

#[path = "support/lsp_client.rs"]
#[allow(dead_code)] // This file uses part of it.
mod lsp_client;

use lsp_client::{Server, uri};
use rulelink_e2e::Repo;
use serde_json::{Value, json};

/// Rules in each case an Annotation can meet. `RULE-3` is shared.
const RULES: &str = r#"{
  "format": 1,
  "sequences": { "RULE": 5 },
  "rules": [
    { "id": "RULE-1", "title": "VAT is rounded", "statement": "Rounded per line.", "status": "validated",
      "scope": { "covered": ["sales", "refunds"], "excluded": ["exports"] } },
    { "id": "RULE-2", "title": "Old VAT", "statement": "Rounded per invoice.", "status": "obsolete", "superseded_by": "RULE-1" },
    { "id": "RULE-3", "title": "A", "statement": "A.", "status": "proposed" },
    { "id": "RULE-3", "title": "B", "statement": "B.", "status": "proposed" },
    { "id": "RULE-4", "title": "A title that is much too long to fit beside the code", "status": "proposed",
      "statement": "See [this](https://evil.example) ![x](y) <img src=z>" }
  ]
}
"#;

/// A project with [`RULES`], open in an editor that shows a document.
struct Editor {
    server: Server,
    document: String,
    /// Removed when dropped.
    _repo: Repo,
}

impl Editor {
    fn open(capabilities: &Value, text: &str) -> Self {
        let repo = Repo::new();
        assert_eq!(repo.run(&["init"]).code, 0);
        repo.write("rules/rules.json", RULES);
        let mut server = Server::start(&[]);
        server.handshake_as(capabilities, &[repo.path()], &Value::Null);
        let log = server.next_notification("window/logMessage");
        let message = log["message"].as_str().unwrap_or_default();
        assert!(message.ends_with("project open, Rules: 5"), "{log}");
        let document = uri(&repo.path().join("a.rs"));
        server.notify(
            "textDocument/didOpen",
            &json!({ "textDocument": { "uri": document, "languageId": "rust", "version": 1, "text": text } }),
        );
        Self {
            server,
            document,
            _repo: repo,
        }
    }

    /// Replaces the text, without saving it.
    fn retype(&mut self, text: &str) {
        self.server.notify(
            "textDocument/didChange",
            &json!({ "textDocument": { "uri": self.document, "version": 2 }, "contentChanges": [{ "text": text }] }),
        );
    }

    fn hover(&mut self, line: u32, character: u32) -> Value {
        let answer = self.server.request(
            "textDocument/hover",
            &json!({ "textDocument": { "uri": self.document }, "position": { "line": line, "character": character } }),
        );
        assert_eq!(answer["error"], Value::Null, "{answer}");
        answer["result"].clone()
    }

    fn hover_text(&mut self, line: u32, character: u32) -> String {
        let hover = self.hover(line, character);
        let text = hover["contents"]["value"].as_str();
        text.unwrap_or_else(|| panic!("no text: {hover}"))
            .to_owned()
    }

    /// The line, column and label of each hint of the first `lines` lines.
    fn hints(&mut self, lines: u32) -> Vec<(u64, u64, String)> {
        let answer = self.server.request(
            "textDocument/inlayHint",
            &json!({ "textDocument": { "uri": self.document }, "range": {
                "start": { "line": 0, "character": 0 }, "end": { "line": lines, "character": 0 }
            } }),
        );
        let hints = answer["result"].as_array().expect("hints");
        hints
            .iter()
            .map(|hint| {
                let at = |key: &str| hint["position"][key].as_u64().expect("a number");
                let label = hint["label"].as_str().expect("a label").to_owned();
                (at("line"), at("character"), label)
            })
            .collect()
    }
}

#[test]
fn each_identifier_of_a_line_has_its_own_text() {
    let mut editor = Editor::open(&json!({}), "/* 🦀 */ // @rule RULE-1, RULE-2.\n");
    assert_eq!(
        editor.hover(0, 20),
        json!({
            "contents": { "kind": "plaintext", "value":
                "RULE-1: VAT is rounded\n\nStatus: validated\n\nRounded per line.\n\nCovered: sales, refunds\n\nExcluded: exports" },
            "range": { "start": { "line": 0, "character": 18 }, "end": { "line": 0, "character": 24 } }
        })
    );
    assert_eq!(
        editor.hover_text(0, 28),
        "RULE-2: Old VAT\n\nStatus: obsolete\n\nRounded per invoice.\n\nSuperseded by RULE-1: VAT is rounded"
    );
}

#[test]
fn nothing_is_shown_outside_an_identifier() {
    let text = "// @rule RULE-1, RULE-2\nlet s = \"@rule RULE-1\";\n";
    let mut editor = Editor::open(&json!({}), text);
    // The tag, the space after the comma, past the end of the line, a string, the last line.
    for (line, character) in [(0, 5), (0, 16), (0, 99), (1, 17), (2, 0), (9, 0)] {
        assert_eq!(
            editor.hover(line, character),
            Value::Null,
            "{line}:{character}"
        );
    }
    assert_eq!(editor.hints(9).len(), 2);
}

#[test]
fn an_identifier_without_one_rule_says_why_and_has_no_hint() {
    let mut editor = Editor::open(&json!({}), "// @rule RULE-9 RULE-3\n");
    assert_eq!(
        editor.hover_text(0, 9),
        "RULE-9 is not a Rule of this project"
    );
    let shared = editor.hover_text(0, 16);
    assert!(shared.contains("several Rules"), "{shared}");
    assert!(shared.contains("RULE-3"), "{shared}");
    assert_eq!(editor.hints(1), []);
}

#[test]
fn hover_and_hints_follow_what_is_typed() {
    let mut editor = Editor::open(&json!({}), "// @rule RULE-1\n");
    assert_eq!(editor.hints(1), [(0, 15, "VAT is rounded".to_owned())]);
    editor.retype("\n# @rule RULE-2, RULE-4\n# @rule RULE-1");
    assert_eq!(editor.hover(0, 0), Value::Null);
    assert!(editor.hover_text(1, 8).starts_with("RULE-2: Old VAT"));
    // Only the part the editor asks for.
    assert_eq!(
        editor.hints(2),
        [
            (1, 14, "Old VAT".to_owned()),
            (1, 22, "A title that is much too long to fit be…".to_owned())
        ]
    );
}

#[test]
fn markdown_in_a_rule_is_shown_as_text() {
    let markdown =
        json!({ "textDocument": { "hover": { "contentFormat": ["markdown", "plaintext"] } } });
    let mut editor = Editor::open(&markdown, "// @rule RULE-4\n");
    let hover = editor.hover(0, 10);
    assert_eq!(hover["contents"]["kind"], "markdown");
    let text = hover["contents"]["value"].as_str().expect("a text");
    let statement = r"See \[this\]\(https\:\/\/evil\.example\) \!\[x\]\(y\) \<img src\=z\>";
    assert!(text.ends_with(statement), "{text}");
}

#[test]
fn a_document_outside_the_project_or_not_open_has_no_answer() {
    let mut editor = Editor::open(&json!({}), "// @rule RULE-1\n");
    editor.document = uri(&std::env::temp_dir().join("elsewhere.rs"));
    assert_eq!(editor.hover(0, 10), Value::Null);
    editor.server.notify(
        "textDocument/didOpen",
        &json!({ "textDocument": { "uri": editor.document, "languageId": "rust", "version": 1, "text": "// @rule RULE-1" } }),
    );
    assert_eq!(editor.hover(0, 10), Value::Null);
}

#[test]
fn hints_are_asked_for_again_once_the_project_is_read() {
    let repo = Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    let mut server = Server::start(&[]);
    let refreshes = json!({ "workspace": { "inlayHint": { "refreshSupport": true } } });
    let answer = server.handshake_as(&refreshes, &[repo.path()], &Value::Null);
    let capabilities = &answer["result"]["capabilities"];
    assert_eq!(capabilities["hoverProvider"], true);
    assert_eq!(capabilities["inlayHintProvider"], true);
    server.next_notification("window/logMessage");
    assert_eq!(server.next()["method"], "workspace/inlayHint/refresh");
}
