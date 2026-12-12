//! Clients of outside services, one module per service. Internal to Rulelink: other crates
//! of this repository use it, it is not offered to users of the Rulelink crates. It depends
//! on no Rulelink crate, so the clients know nothing of Rules.
//!
//! - [`jira_api`]: Jira Cloud and Jira Data Center.

pub mod jira_api;
