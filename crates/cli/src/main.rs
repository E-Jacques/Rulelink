//! The only `main()` of the product (ADR-004).

#![allow(clippy::unused_async, clippy::unused_async_trait_impl)] // skeleton: hooks become truly async later

mod commands;
mod presenter;
mod terminal;

use rulelink_app::runtime::Bootstrap;

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    #[cfg(feature = "lsp")]
    if commands::asks_for_the_server() {
        let code = Bootstrap::execute(&rulelink_lsp::LspEntrypoint).await;
        return std::process::ExitCode::from(code);
    }
    let code = Bootstrap::execute(&commands::CliEntrypoint).await;
    std::process::ExitCode::from(code)
}
