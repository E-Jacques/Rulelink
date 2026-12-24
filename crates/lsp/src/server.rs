use std::io::{ErrorKind, Write};
use std::time::Duration;

use async_lsp::client_monitor::ClientProcessMonitorLayer;
use async_lsp::panic::CatchUnwindLayer;
use async_lsp::server::LifecycleLayer;
use async_lsp::{Error as LoopError, MainLoop};
use rulelink_app::Error;
use rulelink_app::runtime::{
    AppContext, CancellationToken, Entrypoint, Outcome, ShutdownReason, TelemetryConfig, UsageError,
};
use tokio::time::{Instant, timeout_at};
use tokio_util::compat::TokioAsyncReadCompatExt;
use tower_layer::Layer;

use crate::folders::Folders;
use crate::{session, stdout};

/// What `async-lsp` reports when the process of the editor ends. It has no variant of its
/// own; an end-to-end test fails if the words change.
const CLIENT_EXITED: &str = "Client process exited";

/// Longest wait, once the editor has left, for the projects being opened (a session
/// renewed just then has to be kept) and for the last messages to be written.
const FAREWELL: Duration = Duration::from_secs(2);

/// `Entrypoint` of the `rulelink lsp` subcommand.
#[derive(Debug, Default)]
pub struct LspEntrypoint;

impl Entrypoint for LspEntrypoint {
    type Args = ();

    fn name(&self) -> &'static str {
        "rulelink-lsp"
    }

    /// The CLI has read the command line: the server takes no argument.
    fn parse_args(&self) -> Result<Self::Args, UsageError> {
        Ok(())
    }

    fn telemetry(&self, (): &Self::Args) -> TelemetryConfig {
        TelemetryConfig::default()
    }

    fn build_context(
        &self,
        (): &Self::Args,
        cancel: CancellationToken,
    ) -> Result<AppContext, Error> {
        Ok(AppContext { cancel })
    }

    async fn run(&self, ctx: &AppContext) -> Outcome {
        match serve(&ctx.cancel).await {
            Ok(()) => Outcome::Success,
            Err(error) => Outcome::Failed(error),
        }
    }

    /// On the error output: standard output carries protocol messages only. It may quote what
    /// the server was sent, so control characters are escaped.
    fn report_failure(&self, failure: &dyn std::fmt::Display) {
        let failure = failure.to_string();
        let mut line = String::with_capacity(failure.len());
        for c in failure.chars() {
            if c.is_control() {
                line.extend(c.escape_default());
            } else {
                line.push(c);
            }
        }
        // Not `eprintln!`, which panics when the error output cannot be written.
        let _ = writeln!(std::io::stderr(), "{}: {line}", self.name());
    }

    async fn shutdown(&self, _ctx: &AppContext, _reason: ShutdownReason) {}
}

/// Serves the editor over the standard input and output until it leaves.
async fn serve(cancel: &CancellationToken) -> Result<(), Error> {
    let (folders, opener) = Folders::new();
    let (server, client) = MainLoop::new_server(|client| {
        let session = CatchUnwindLayer::default().layer(session::router(client.clone(), folders));
        LifecycleLayer::default().layer(ClientProcessMonitorLayer::new(client).layer(session))
    });
    let opening = tokio::spawn(opener.run(client, cancel.clone()));
    let (output, writing) = stdout::write();
    let outcome = server
        .run_buffered(tokio::io::stdin().compat(), output)
        .await;
    cancel.cancel();
    let deadline = Instant::now() + FAREWELL;
    // Out of time or not, there is nobody left to tell.
    let _ = timeout_at(deadline, opening).await;
    let written = match timeout_at(deadline, writing).await {
        Ok(Ok(Err(cause))) => Err(LoopError::Io(cause)),
        _ => Ok(()),
    };
    // The main loop does not see why a write failed, only that the output is gone.
    for result in [outcome, written] {
        match result {
            Err(error) if !has_left(&error) => {
                return Err(Error::Internal(format!(
                    "the exchange with the editor failed: {error}"
                )));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Whether the main loop stopped because there is no editor any more: it closed the input
/// or the output (a pipe, or a socket for some editors), or its process ended.
fn has_left(error: &LoopError) -> bool {
    match error {
        LoopError::Eof => true,
        LoopError::Protocol(reason) => reason == CLIENT_EXITED,
        LoopError::Io(cause) => {
            matches!(
                cause.kind(),
                ErrorKind::BrokenPipe
                    | ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::UnexpectedEof
            )
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_output_closed_by_the_editor_is_not_a_failure() {
        for kind in [ErrorKind::BrokenPipe, ErrorKind::ConnectionReset] {
            assert!(has_left(&LoopError::Io(kind.into())), "{kind}");
        }
        assert!(!has_left(&LoopError::Io(ErrorKind::StorageFull.into())));
    }
}
