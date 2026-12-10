//! The Recipes built into Rulelink. Each implements [`Recipe`]; the core finds them by
//! identifier in its registry.

mod file_import;
mod import;

pub use file_import::FileImport;

#[cfg(doc)]
use rulelink_adapter_sdk::Recipe;
