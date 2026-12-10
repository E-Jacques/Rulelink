//! What can go wrong when talking to Jira.

/// A failure of the Jira client. Each variant is one cause.
#[derive(Debug, thiserror::Error)]
pub enum JiraError {
    /// An environment variable that holds a credential is not set or is empty.
    #[error("set the environment variable {variable} to authenticate to Jira")]
    MissingCredentials {
        /// The variable.
        variable: String,
    },
    /// Jira refused the credentials.
    #[error(
        "Jira refused the credentials (HTTP {status}): check the environment variable {variable}"
    )]
    CredentialsRefused {
        /// The variable that holds the token.
        variable: String,
        /// The HTTP status, 401 or 403.
        status: u16,
    },
    /// The site URL cannot be used.
    #[error("the Jira URL `{url}` is not valid: {reason}")]
    InvalidUrl {
        /// The URL as given.
        url: String,
        /// Why.
        reason: String,
    },
    /// Jira could not be reached, after retries.
    #[error("Jira cannot be reached at {url}: {cause}")]
    Unreachable {
        /// The URL requested.
        url: String,
        /// The last failure.
        cause: String,
    },
    /// Jira answered with an error status.
    #[error("Jira answered HTTP {status} to {url}{}", messages_suffix(.messages))]
    Rejected {
        /// The HTTP status.
        status: u16,
        /// The URL requested.
        url: String,
        /// The error messages Jira gave, if any.
        messages: Vec<String>,
    },
    /// The HTTP client itself failed, before any request reached Jira.
    #[error("the Jira client cannot work: {cause}")]
    Client {
        /// What failed.
        cause: String,
    },
    /// Jira answered something this client cannot read.
    #[error("Jira sent an unexpected answer to {url}: {cause}")]
    InvalidResponse {
        /// The URL requested.
        url: String,
        /// What is wrong with it.
        cause: String,
    },
}

fn messages_suffix(messages: &[String]) -> String {
    if messages.is_empty() {
        String::new()
    } else {
        format!(": {}", messages.join("; "))
    }
}
