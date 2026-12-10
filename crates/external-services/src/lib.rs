//! Clients of outside services, one module per service. The crate depends on no Rulelink
//! crate, so it can be used, and later published, on its own.
//!
//! - [`jira_api`]: Jira Cloud and Jira Data Center.

pub mod jira_api;
