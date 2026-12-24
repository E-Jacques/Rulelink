//! What the editor sends, and what each message does.

use std::ops::ControlFlow;

use async_lsp::lsp_types::{
    InitializeParams, InitializeResult, LogMessageParams, MessageType, OneOf, ServerCapabilities,
    ServerInfo, ShowMessageParams, TextDocumentSyncCapability, TextDocumentSyncKind,
    TextDocumentSyncOptions, Url, WorkspaceFoldersServerCapabilities, WorkspaceServerCapabilities,
    notification, request,
};
use async_lsp::router::Router;
use async_lsp::{ClientSocket, ResponseError};
use rulelink_app::runtime::CancellationToken;

use crate::documents::Documents;
use crate::folders::{Folders, Opened, Told};

/// What the server knows of the editor that started it.
pub struct Session {
    client: ClientSocket,
    /// The folders `initialize` names, until the editor is ready to hear about them.
    waiting: Vec<Url>,
    folders: Folders,
    documents: Documents,
}

/// Whether the server goes on after a notification.
type Handled = ControlFlow<async_lsp::Result<()>>;

/// The handlers of every message the server understands. Notifications are handled one at a
/// time, in the order the editor sent them.
pub fn router(client: ClientSocket, cancel: CancellationToken) -> Router<Session, ResponseError> {
    let mut router = Router::new(Session {
        folders: Folders::new(client.clone(), cancel),
        client,
        waiting: Vec::new(),
        documents: Documents::default(),
    });
    router
        .request::<request::Initialize, _>(|session, params| {
            session.waiting = folders_of(params);
            std::future::ready(Ok(description()))
        })
        .request::<request::Shutdown, _>(|_, ()| std::future::ready(Ok(())))
        .event::<Opened>(|session, opened| {
            session.folder_opened(opened);
            ControlFlow::Continue(())
        })
        // The protocol has many the server has no use for: they are no reason to stop.
        .unhandled_notification(|_, _| ControlFlow::Continue(()));
    follow_folders(&mut router);
    follow_documents(&mut router);
    router
}

fn follow_folders(router: &mut Router<Session, ResponseError>) {
    router
        .notification::<notification::Initialized>(|session, _| -> Handled {
            for uri in std::mem::take(&mut session.waiting) {
                session.open_folder(uri);
            }
            ControlFlow::Continue(())
        })
        .notification::<notification::DidChangeWorkspaceFolders>(|session, params| {
            for folder in params.event.removed {
                session.folders.close(&folder.uri);
            }
            for folder in params.event.added {
                session.open_folder(folder.uri);
            }
            ControlFlow::Continue(())
        });
}

fn follow_documents(router: &mut Router<Session, ResponseError>) {
    router
        .notification::<notification::DidOpenTextDocument>(|session, params| {
            let document = params.text_document;
            session.documents.open(document.uri, document.text);
            ControlFlow::Continue(())
        })
        .notification::<notification::DidChangeTextDocument>(|session, params| {
            let uri = params.text_document.uri;
            session.documents.change(&uri, params.content_changes);
            ControlFlow::Continue(())
        })
        .notification::<notification::DidCloseTextDocument>(|session, params| {
            session.documents.close(&params.text_document.uri);
            ControlFlow::Continue(())
        });
}

impl Session {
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
