//! A client of Jira Cloud and Jira Data Center, behind one interface (**Bridge**: the edition
//! decides the endpoints, the authentication, the pagination and the text format).
//!
//! ```no_run
//! use rulelink_external_services::jira_api::{JiraClient, JiraConfig};
//!
//! # async fn run() -> Result<(), rulelink_external_services::jira_api::JiraError> {
//! let config = JiraConfig::new("https://acme.atlassian.net", "JIRA_EMAIL", "JIRA_TOKEN");
//! let jira = JiraClient::connect(config).await?;
//! for issue in jira.search("project = FAC AND labels = business-rule").await? {
//!     println!("{} {}\n{}", issue.key, issue.url, issue.description);
//! }
//! # Ok(())
//! # }
//! ```

mod adf;
mod agile;
mod error;
mod http;
mod search;
mod wiki;

use std::time::Duration;

use serde::Deserialize;

pub use agile::{Sprint, SprintState};
pub use error::JiraError;

use http::{Auth, Http};

/// The editions this client speaks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    /// Jira Cloud: REST v3, email and API token.
    Cloud,
    /// Jira Data Center (or Server): REST v2, personal access token.
    DataCenter,
}

/// Which edition to speak to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditionChoice {
    /// Ask the server (`/rest/api/2/serverInfo`, without credentials).
    #[default]
    Auto,
    /// Jira Cloud.
    Cloud,
    /// Jira Data Center.
    DataCenter,
}

/// How to reach a Jira site. Credentials are never held here: only the names of the
/// environment variables that hold them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JiraConfig {
    /// The site, such as `https://acme.atlassian.net`.
    pub url: String,
    /// The edition, or [`EditionChoice::Auto`].
    pub edition: EditionChoice,
    /// The variable holding the account email (Cloud only).
    pub email_variable: String,
    /// The variable holding the API token (Cloud) or personal access token (Data Center).
    pub token_variable: String,
    /// Issues asked for per page.
    pub page_size: u32,
    /// Longest wait for one answer.
    pub timeout: Duration,
    /// Retries of a request after a `429`, a `5xx` or a network failure.
    pub retries: u32,
}

impl JiraConfig {
    /// A configuration with the defaults: edition detected, 50 issues per page, 30 s per
    /// request, 3 retries.
    #[must_use]
    pub fn new(
        url: impl Into<String>,
        email_variable: impl Into<String>,
        token_variable: impl Into<String>,
    ) -> Self {
        Self {
            url: url.into(),
            edition: EditionChoice::Auto,
            email_variable: email_variable.into(),
            token_variable: token_variable.into(),
            page_size: 50,
            timeout: Duration::from_secs(30),
            retries: 3,
        }
    }
}

/// A Jira issue, its description converted to plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// Its key, such as `FAC-1402`.
    pub key: String,
    /// Its summary.
    pub summary: String,
    /// The page of the issue.
    pub url: String,
    /// The description as plain text: one line per paragraph and per list item.
    pub description: String,
}

/// A connected client: its edition is known and its credentials were accepted.
#[derive(Debug, Clone)]
pub struct JiraClient {
    http: Http,
    base: String,
    edition: Edition,
    auth: Auth,
    page_size: u32,
}

impl JiraClient {
    /// Connects with the credentials of the process environment.
    ///
    /// # Errors
    /// As [`connect_with`](Self::connect_with).
    pub async fn connect(config: JiraConfig) -> Result<Self, JiraError> {
        Self::connect_with(config, |name| std::env::var(name).ok()).await
    }

    /// Detects the edition if asked, reads the credentials through `env`, and checks that
    /// Jira accepts them.
    ///
    /// # Errors
    /// [`JiraError::InvalidUrl`]; [`JiraError::MissingCredentials`] naming the variable that
    /// is not set; [`JiraError::CredentialsRefused`]; or a failure to reach Jira.
    pub async fn connect_with(
        config: JiraConfig,
        env: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, JiraError> {
        let base = base_url(&config.url)?;
        let http = Http::new(config.timeout, config.retries)?;
        let edition = match config.edition {
            EditionChoice::Cloud => Edition::Cloud,
            EditionChoice::DataCenter => Edition::DataCenter,
            EditionChoice::Auto => detect(&http, &base).await?,
        };
        let auth = credentials(edition, &config, env)?;
        let client = Self {
            http,
            base,
            edition,
            auth,
            page_size: config.page_size.max(1),
        };
        client.check_credentials().await?;
        Ok(client)
    }

    /// The edition spoken to.
    #[must_use]
    pub fn edition(&self) -> Edition {
        self.edition
    }

    /// The page of the issue `key`.
    #[must_use]
    pub fn issue_url(&self, key: &str) -> String {
        format!("{}/browse/{key}", self.base)
    }

    fn api(&self, path: &str) -> String {
        let version = match self.edition {
            Edition::Cloud => 3,
            Edition::DataCenter => 2,
        };
        format!("{}/rest/api/{version}/{path}", self.base)
    }

    /// The Agile API (boards and sprints): the same on both editions.
    fn agile(&self, path: &str) -> String {
        format!("{}/rest/agile/1.0/{path}", self.base)
    }

    /// Asks who the credentials belong to. Here, and only here, a `403` also means the
    /// credentials are refused.
    async fn check_credentials(&self) -> Result<(), JiraError> {
        let url = self.api("myself");
        let checked = self
            .http
            .json::<serde_json::Value>(self.http.get(&url), &self.auth, &url)
            .await;
        match checked {
            Ok(_) => Ok(()),
            Err(JiraError::Rejected { status: 403, .. }) => Err(JiraError::CredentialsRefused {
                variable: self.auth.variable().unwrap_or_default().to_owned(),
                status: 403,
            }),
            Err(err) => Err(err),
        }
    }
}

/// Checks a site URL as [`JiraClient::connect`] will, without contacting it: so that a
/// caller can refuse it with its other settings.
///
/// ```
/// use rulelink_external_services::jira_api::check_url;
///
/// assert!(check_url("https://acme.atlassian.net/").is_ok());
/// assert!(check_url("acme.atlassian.net").is_err());
/// ```
///
/// # Errors
/// [`JiraError::InvalidUrl`] saying why.
pub fn check_url(url: &str) -> Result<(), JiraError> {
    base_url(url).map(|_| ())
}

/// The site URL without its trailing `/`. Only `http` and `https` are accepted.
fn base_url(url: &str) -> Result<String, JiraError> {
    let trimmed = url.trim().trim_end_matches('/');
    let invalid = |reason: &str| JiraError::InvalidUrl {
        url: url.to_owned(),
        reason: reason.to_owned(),
    };
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| invalid("it must start with https:// or http://"))?;
    if rest.contains(['?', '#']) {
        return Err(invalid("it must not hold a query or a fragment"));
    }
    if rest.is_empty() || rest.contains(char::is_whitespace) {
        return Err(invalid("it names no host"));
    }
    Ok(trimmed.to_owned())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerInfo {
    deployment_type: Option<String>,
}

/// What to do when the edition cannot be detected.
const DETECTION_HINT: &str = "set the edition explicitly to skip detection";

/// The edition the server names: `Cloud`, or `Server` and `DataCenter` for Data Center.
async fn detect(http: &Http, base: &str) -> Result<Edition, JiraError> {
    let url = format!("{base}/rest/api/2/serverInfo");
    let info: ServerInfo = match http.json(http.get(&url), &Auth::Anonymous, &url).await {
        Ok(info) => info,
        // Some sites refuse anonymous requests, even for the server information.
        Err(JiraError::Rejected {
            status,
            url,
            mut messages,
        }) => {
            messages.push(DETECTION_HINT.to_owned());
            return Err(JiraError::Rejected {
                status,
                url,
                messages,
            });
        }
        Err(err) => return Err(err),
    };
    match info.deployment_type.as_deref() {
        Some("Cloud") => Ok(Edition::Cloud),
        Some("Server" | "DataCenter") => Ok(Edition::DataCenter),
        other => Err(JiraError::InvalidResponse {
            url,
            cause: format!("unknown deploymentType {other:?}; {DETECTION_HINT}"),
        }),
    }
}

fn credentials(
    edition: Edition,
    config: &JiraConfig,
    env: impl Fn(&str) -> Option<String>,
) -> Result<Auth, JiraError> {
    let read = |variable: &str| {
        env(variable)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| JiraError::MissingCredentials {
                variable: variable.to_owned(),
            })
    };
    let token = read(&config.token_variable)?;
    Ok(match edition {
        Edition::Cloud => Auth::Basic {
            email: read(&config.email_variable)?,
            token,
            variable: config.token_variable.clone(),
        },
        Edition::DataCenter => Auth::Bearer {
            token,
            variable: config.token_variable.clone(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_url_needs_a_scheme_and_a_host() {
        assert_eq!(
            base_url(" https://acme.atlassian.net/ ").ok().as_deref(),
            Some("https://acme.atlassian.net")
        );
        for bad in [
            "acme.atlassian.net",
            "https://",
            "ftp://x",
            "https://a b",
            "https://x?a",
            "https://x#a",
        ] {
            assert!(base_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn cloud_needs_an_email_and_a_token_data_center_a_token() {
        let config = JiraConfig::new("https://x", "MAIL", "TOKEN");
        let only_token = |name: &str| (name == "TOKEN").then(|| "t".to_owned());
        let missing = credentials(Edition::Cloud, &config, only_token);
        assert!(
            matches!(missing, Err(JiraError::MissingCredentials { ref variable }) if variable == "MAIL")
        );
        assert!(credentials(Edition::DataCenter, &config, only_token).is_ok());
        let blank = credentials(Edition::DataCenter, &config, |_| Some(" ".to_owned()));
        assert!(
            matches!(blank, Err(JiraError::MissingCredentials { ref variable }) if variable == "TOKEN")
        );
    }
}
