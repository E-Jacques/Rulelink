//! Language server loop, mounted by the CLI as the `lsp` subcommand.
//!
//! It translates between the Language Server Protocol and `rulelink-app`, and holds no rule
//! about Rules. See `docs/architecture/08-ide-integration.md`.

mod documents;
mod folders;
mod positions;
mod rule_text;
mod server;
mod session;
mod stdout;
mod visible;

pub use server::LspEntrypoint;
