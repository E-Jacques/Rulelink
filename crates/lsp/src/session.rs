//! What the editor sends, and what each message does.

use std::ops::ControlFlow;

use async_lsp::lsp_types::notification::Notification;
use async_lsp::lsp_types::{
    ClientCapabilities, DidChangeWorkspaceFoldersParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, Hover, HoverContents, HoverProviderCapability, InitializeParams,
    InitializeResult, InlayHint, InlayHintLabel, InlayHintParams, LogMessageParams, MarkupKind,
    MessageType, OneOf, ServerCapabilities, ServerInfo, ShowMessageParams,
    TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentPositionParams,
    TextDocumentSyncCapability, TextDocumentSyncKind, TextDocumentSyncOptions, Url,
    WorkspaceFoldersServerCapabilities, WorkspaceServerCapabilities, notification, request,
};
use async_lsp::router::Router;
use async_lsp::{AnyNotification, ClientSocket, ResponseError};
use rulelink_app::{Citation, citations};
use serde::Deserialize;
use serde_json::{Value, from_value};

use crate::documents::Documents;
use crate::folders::{Folders, Opened, Told};
use crate::positions::{Positions, lsp_to_offset};
use crate::rule_text;

/// What the server knows of the editor that started it.
pub struct Session {
    client: ClientSocket,
    /// The folders `initialize` names, until the editor is ready to hear about them.
    waiting: Vec<Url>,
    folders: Folders,
    documents: Documents,
    editor: Editor,
}

/// What the editor said it can do.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Editor {
    /// How it wants the text of a hover.
    hover: MarkupKind,
    /// Whether it asks for the hints again when told to.
    refreshes_hints: bool,
}

/// The part of `textDocument/didChange` the server reads. The version is left out: clients
/// of an older protocol may send none.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Changed {
    text_document: TextDocumentIdentifier,
    content_changes: Vec<TextDocumentContentChangeEvent>,
}

/// The handlers of every message the server understands. Notifications are handled one at a
/// time, in the order the editor sent them.
pub fn router(client: ClientSocket, folders: Folders) -> Router<Session, ResponseError> {
    let mut router = Router::new(Session {
        client,
        waiting: Vec::new(),
        folders,
        documents: Documents::default(),
        editor: Editor::from(&ClientCapabilities::default()),
    });
    router
        .request::<request::Initialize, _>(|session, params| {
            session.editor = Editor::from(&params.capabilities);
            session.waiting = folders_of(params);
            std::future::ready(Ok(description()))
        })
        .request::<request::Shutdown, _>(|_, ()| std::future::ready(Ok(())))
        .request::<request::HoverRequest, _>(|session, params| {
            std::future::ready(Ok(session.hover(&params.text_document_position_params)))
        })
        .request::<request::InlayHintRequest, _>(|session, params| {
            std::future::ready(Ok(session.hints(&params)))
        })
        .event::<Opened>(|session, opened| {
            session.folder_opened(opened);
            ControlFlow::Continue(())
        })
        // Every notification comes here: the router's own handlers stop the server when they
        // cannot read one, and the editor would lose it for a document it need not follow.
        .unhandled_notification(|session, AnyNotification { method, params, .. }| {
            if let Err(cause) = session.notified(&method, params) {
                session.tell(Told::Log(format!(
                    "{method} cannot be read, ignored: {cause}"
                )));
            }
            ControlFlow::Continue(())
        });
    router
}

impl Session {
    /// Handles a notification. One the server has no use for does nothing.
    fn notified(&mut self, method: &str, params: Value) -> serde_json::Result<()> {
        match method {
            notification::Initialized::METHOD => {
                for uri in std::mem::take(&mut self.waiting) {
                    self.open_folder(uri);
                }
            }
            notification::DidChangeWorkspaceFolders::METHOD => {
                let DidChangeWorkspaceFoldersParams { event } = from_value(params)?;
                for folder in event.removed {
                    self.folders.close(&folder.uri);
                }
                self.refresh_hints();
                for folder in event.added {
                    self.open_folder(folder.uri);
                }
            }
            notification::DidOpenTextDocument::METHOD => {
                let opened: DidOpenTextDocumentParams = from_value(params)?;
                let document = opened.text_document;
                self.documents.open(document.uri, document.text);
            }
            notification::DidChangeTextDocument::METHOD => {
                let document = params["textDocument"]["uri"].as_str().map(Url::parse);
                let changed: Changed = from_value(params).inspect_err(|_| {
                    // Its text is no longer the one the editor shows.
                    if let Some(Ok(uri)) = document {
                        self.documents.close(&uri);
                    }
                })?;
                let uri = changed.text_document.uri;
                self.documents.change(&uri, changed.content_changes);
            }
            notification::DidCloseTextDocument::METHOD => {
                let closed: DidCloseTextDocumentParams = from_value(params)?;
                self.documents.close(&closed.text_document.uri);
            }
            _ => {}
        }
        Ok(())
    }

    /// A folder that is not on this machine's disk cannot be read: it is only logged.
    fn open_folder(&mut self, uri: Url) {
        match uri.to_file_path() {
            Ok(root) => self.folders.open(uri, root),
            Err(()) => self.tell(Told::Log(format!("{uri}: not a local folder, ignored"))),
        }
    }

    fn folder_opened(&mut self, opened: Opened) {
        for told in self.folders.opened(opened) {
            self.tell(told);
        }
        self.refresh_hints();
    }

    /// The Rule cited at a place of an open document; nothing if no Identifier is there.
    fn hover(&self, place: &TextDocumentPositionParams) -> Option<Hover> {
        let uri = &place.text_document.uri;
        let (text, rules) = (self.documents.text(uri)?, self.folders.rules_for(uri)?);
        let offset = lsp_to_offset(text, place.position);
        // The end counts: it is where the cursor is after typing the Identifier.
        let cited = citations(text)
            .into_iter()
            .find(|cited| cited.range.start <= offset && offset <= cited.range.end)?;
        let range = Positions::of(text).range(&cited.range);
        // The offset of a position past the end of a line is the end of that line.
        (place.position <= range.end).then(|| Hover {
            contents: HoverContents::Markup(rule_text::hover(
                rules,
                &cited.id,
                self.editor.hover.clone(),
            )),
            range: Some(range),
        })
    }

    /// The title of each Rule cited in a part of an open document, after its Identifier.
    fn hints(&self, asked: &InlayHintParams) -> Option<Vec<InlayHint>> {
        let uri = &asked.text_document.uri;
        let (text, rules) = (self.documents.text(uri)?, self.folders.rules_for(uri)?);
        let part = lsp_to_offset(text, asked.range.start)..=lsp_to_offset(text, asked.range.end);
        let positions = Positions::of(text);
        let hint = |cited: Citation| {
            let rule = rules.find(&cited.id).ok()??;
            Some(InlayHint {
                position: positions.at(cited.range.end),
                label: InlayHintLabel::String(rule_text::hint(rule)?),
                kind: None,
                text_edits: None,
                tooltip: None,
                padding_left: Some(true),
                padding_right: None,
                data: None,
            })
        };
        let cited = citations(text).into_iter();
        Some(
            cited
                .filter(|cited| part.contains(&cited.range.end))
                .filter_map(hint)
                .collect(),
        )
    }

    /// Tells the editor to ask for the hints again: it asks when a document opens, often
    /// before the project is read.
    fn refresh_hints(&self) {
        if self.editor.refreshes_hints {
            let client = self.client.clone();
            tokio::spawn(async move {
                // Whether the editor does it or not changes nothing here.
                let _ = client.request::<request::InlayHintRefreshRequest>(()).await;
            });
        }
    }

    fn tell(&self, told: Told) {
        let (typ, message) = match told {
            Told::Error(message) => (MessageType::ERROR, message),
            Told::Warning(message) => (MessageType::WARNING, message),
            Told::Log(message) => {
                let typ = MessageType::INFO;
                let log = LogMessageParams { typ, message };
                // Refused once the server has stopped, here and below.
                let _ = self.client.notify::<notification::LogMessage>(log);
                return;
            }
        };
        let shown = ShowMessageParams { typ, message };
        let _ = self.client.notify::<notification::ShowMessage>(shown);
    }
}

impl From<&ClientCapabilities> for Editor {
    fn from(can: &ClientCapabilities) -> Self {
        let hover = can.text_document.as_ref().and_then(|t| t.hover.as_ref());
        let formats = hover.and_then(|hover| hover.content_format.as_ref());
        let hints = can.workspace.as_ref().and_then(|w| w.inlay_hint.as_ref());
        Self {
            hover: match formats {
                Some(formats) if formats.contains(&MarkupKind::Markdown) => MarkupKind::Markdown,
                _ => MarkupKind::PlainText,
            },
            refreshes_hints: hints.and_then(|hints| hints.refresh_support) == Some(true),
        }
    }
}

/// The folders the editor has open. An editor that knows only one names it `rootUri`.
fn folders_of(params: InitializeParams) -> Vec<Url> {
    #[expect(deprecated, reason = "the only folder an older client gives")]
    let root = params.root_uri;
    match params.workspace_folders {
        Some(folders) => folders.into_iter().map(|folder| folder.uri).collect(),
        None => root.into_iter().collect(),
    }
}

/// What the server is and can do. Positions are in UTF-16 units, as the protocol has it
/// unless told otherwise.
fn description() -> InitializeResult {
    InitializeResult {
        capabilities: ServerCapabilities {
            text_document_sync: Some(TextDocumentSyncCapability::Options(
                TextDocumentSyncOptions {
                    open_close: Some(true),
                    change: Some(TextDocumentSyncKind::INCREMENTAL),
                    ..TextDocumentSyncOptions::default()
                },
            )),
            hover_provider: Some(HoverProviderCapability::Simple(true)),
            inlay_hint_provider: Some(OneOf::Left(true)),
            workspace: Some(WorkspaceServerCapabilities {
                workspace_folders: Some(WorkspaceFoldersServerCapabilities {
                    supported: Some(true),
                    change_notifications: Some(OneOf::Left(true)),
                }),
                file_operations: None,
            }),
            ..ServerCapabilities::default()
        },
        server_info: Some(ServerInfo {
            name: "rulelink".to_owned(),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const DOCUMENT: &str = "file:///a.rs";

    fn session() -> Session {
        Session {
            client: ClientSocket::new_closed(),
            waiting: Vec::new(),
            folders: Folders::new().0,
            documents: Documents::default(),
            editor: Editor::from(&ClientCapabilities::default()),
        }
    }

    fn notify(session: &mut Session, method: &str, params: Value) {
        if let Err(cause) = session.notified(method, params) {
            panic!("{method}: {cause}");
        }
    }

    #[test]
    fn a_document_is_followed_from_open_to_close() {
        let mut session = session();
        let uri = Url::parse(DOCUMENT).unwrap_or_else(|e| panic!("{e}"));
        notify(
            &mut session,
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": DOCUMENT, "languageId": "rust", "version": 1, "text": "a" } }),
        );
        assert_eq!(session.documents.text(&uri), Some("a"));
        // Clients of an older protocol may send no version.
        notify(
            &mut session,
            "textDocument/didChange",
            json!({ "textDocument": { "uri": DOCUMENT, "version": null }, "contentChanges": [{ "text": "b" }] }),
        );
        assert_eq!(session.documents.text(&uri), Some("b"));
        notify(
            &mut session,
            "textDocument/didClose",
            json!({ "textDocument": { "uri": DOCUMENT } }),
        );
        assert_eq!(session.documents.text(&uri), None);
    }

    #[test]
    fn a_document_whose_change_cannot_be_read_is_forgotten() {
        let mut session = session();
        let uri = Url::parse(DOCUMENT).unwrap_or_else(|e| panic!("{e}"));
        session.documents.open(uri.clone(), "a".to_owned());
        let bad = json!({ "textDocument": { "uri": DOCUMENT }, "contentChanges": 3 });
        assert!(session.notified("textDocument/didChange", bad).is_err());
        assert_eq!(session.documents.text(&uri), None);
    }

    #[test]
    fn a_folder_removed_from_the_workspace_is_forgotten() {
        let mut session = session();
        let folder = json!({ "uri": "file:///project", "name": "project" });
        let method = "workspace/didChangeWorkspaceFolders";
        let added = json!({ "event": { "added": [folder], "removed": [] } });
        notify(&mut session, method, added);
        assert_eq!(session.folders.len(), 1);
        let removed = json!({ "event": { "added": [], "removed": [folder] } });
        notify(&mut session, method, removed);
        assert_eq!(session.folders.len(), 0);
    }
}
