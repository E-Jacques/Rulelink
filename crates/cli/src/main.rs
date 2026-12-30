//! The only `main()` of the product (ADR-004).

#![allow(clippy::unused_async, clippy::unused_async_trait_impl)] // skeleton: hooks become truly async later

mod commands;
mod presenter;
mod terminal;

use std::process::ExitCode;

use rulelink_app::Error;
use rulelink_app::runtime::{Bootstrap, Entrypoint};
use tokio::runtime::Builder;

/// Threads that open projects while the main one answers the editor.
#[cfg(feature = "lsp")]
const SERVER_WORKERS: usize = 2;

fn main() -> ExitCode {
    #[cfg(feature = "lsp")]
    if commands::asks_for_the_server() {
        return serve();
    }
    match Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => {
            ExitCode::from(runtime.block_on(Bootstrap::execute(&commands::CliEntrypoint)))
        }
        Err(cause) => no_runtime(&commands::CliEntrypoint, &cause),
    }
}

/// Runs the language server. When it stops, the process ends without waiting for the threads
/// of the runtime: one reads the standard input for as long as the editor keeps it open,
/// another may be looking for the address of a Remote.
#[cfg(feature = "lsp")]
fn serve() -> ExitCode {
    let entry = rulelink_lsp::LspEntrypoint;
    let mut runtime = Builder::new_multi_thread();
    match runtime.worker_threads(SERVER_WORKERS).enable_all().build() {
        Ok(runtime) => {
            let code = runtime.block_on(Bootstrap::execute(&entry));
            runtime.shutdown_background();
            ExitCode::from(code)
        }
        Err(cause) => no_runtime(&entry, &cause),
    }
}

/// The system refuses what the runtime needs (threads, descriptors).
fn no_runtime(entry: &impl Entrypoint, cause: &std::io::Error) -> ExitCode {
    let error = Error::Internal(format!("cannot start: {cause}"));
    entry.report_failure(&error);
    ExitCode::from(error.exit_code())
}
