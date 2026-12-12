//! The Recipes built into Rulelink. Each implements [`Recipe`]; the core finds them by
//! identifier in its registry.

mod file_import;
mod import;
mod jira;
mod jira_import;

pub use file_import::FileImport;
pub use jira_import::JiraImport;

#[cfg(doc)]
use rulelink_adapter_sdk::Recipe;
