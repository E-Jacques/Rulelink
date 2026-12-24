use std::io::ErrorKind;

use async_lsp::client_monitor::ClientProcessMonitorLayer;
use async_lsp::panic::CatchUnwindLayer;
use async_lsp::server::LifecycleLayer;
use async_lsp::{Error as LoopError, MainLoop};
use futures::io::AllowStdIo;
use rulelink_app::Error;
use rulelink_app::runtime::{
    AppContext, CancellationToken, Entrypoint, Outcome, ShutdownReason, TelemetryConfig, UsageError,
};
use tower_layer::Layer;

use crate::{session, stdin};

/// What `async-lsp` reports when the process of the editor ends. It has no variant of its
/// own; an end-to-end test fails if the words change.
const CLIENT_EXITED: &str = "Client process exited";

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

    /// On the error output: standard output carries protocol messages only.
    #[expect(
        clippy::disallowed_macros,
        reason = "the server has no Presenter; its own failure message is not outside text"
    )]
    fn report_failure(&self, failure: &dyn std::fmt::Display) {
        eprintln!("{}: {failure}", self.name());
    }

    /// Projects still being opened are given up.
    async fn shutdown(&self, ctx: &AppContext, _reason: ShutdownReason) {
        ctx.cancel.cancel();
    }
}

/// Serves the editor over the standard input and output until it leaves.
async fn serve(cancel: &CancellationToken) -> Result<(), Error> {
    let (server, _) = MainLoop::new_server(|client| {
        let session =
            CatchUnwindLayer::default().layer(session::router(client.clone(), cancel.clone()));
        LifecycleLayer::default().layer(ClientProcessMonitorLayer::new(client).layer(session))
    });
    let input = stdin::read().map_err(|e| Error::Internal(format!("cannot read messages: {e}")))?;
    let output = AllowStdIo::new(std::io::stdout());
    match server.run(input, output).await {
        Err(error) if !has_left(&error) => Err(Error::Internal(format!(
            "the exchange with the editor failed: {error}"
        ))),
        _ => Ok(()),
    }
}

/// Whether the main loop stopped because there is no editor any more: it closed the input
/// or the output, or its process ended.
fn has_left(error: &LoopError) -> bool {
    match error {
        LoopError::Eof => true,
        LoopError::Protocol(reason) => reason == CLIENT_EXITED,
        LoopError::Io(cause) => {
            matches!(
                cause.kind(),
                ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof
            )
        }
        _ => false,
    }
}
