//! Requests to Jira: authentication, timeouts, `429` with `Retry-After`, bounded backoff.

use std::time::Duration;

use reqwest::{RequestBuilder, Response, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::JiraError;

/// Longest wait accepted from a `Retry-After` header.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

/// First wait of the exponential backoff, doubled at each retry.
const FIRST_BACKOFF: Duration = Duration::from_millis(250);

/// How a request authenticates.
#[derive(Clone)]
pub(crate) enum Auth {
    /// Jira Cloud: email and API token, basic authentication.
    Basic {
        email: String,
        token: String,
        /// The variable the token came from, to name it when refused.
        variable: String,
    },
    /// Jira Data Center: personal access token.
    Bearer { token: String, variable: String },
    /// No credentials: only for the server information.
    Anonymous,
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print a secret.
        f.write_str(match self {
            Self::Basic { .. } => "Basic(..)",
            Self::Bearer { .. } => "Bearer(..)",
            Self::Anonymous => "Anonymous",
        })
    }
}

impl Auth {
    fn apply(&self, request: RequestBuilder) -> RequestBuilder {
        match self {
            Self::Basic { email, token, .. } => request.basic_auth(email, Some(token)),
            Self::Bearer { token, .. } => request.bearer_auth(token),
            Self::Anonymous => request,
        }
    }

    pub(crate) fn variable(&self) -> Option<&str> {
        match self {
            Self::Basic { variable, .. } | Self::Bearer { variable, .. } => Some(variable),
            Self::Anonymous => None,
        }
    }
}

/// Sends requests with retries.
#[derive(Debug, Clone)]
pub(crate) struct Http {
    client: reqwest::Client,
    retries: u32,
}

impl Http {
    pub(crate) fn new(timeout: Duration, retries: u32) -> Result<Self, JiraError> {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .user_agent(concat!("external-services/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| JiraError::Client {
                cause: e.to_string(),
            })?;
        Ok(Self { client, retries })
    }

    pub(crate) fn get(&self, url: &str) -> RequestBuilder {
        self.client.get(url)
    }

    pub(crate) fn post(&self, url: &str) -> RequestBuilder {
        self.client.post(url)
    }

    /// Sends `request` with `auth` and reads a JSON answer. Retries on `429` (after
    /// `Retry-After`), on `5xx` and on network failures, up to the configured number of times.
    pub(crate) async fn json<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
        auth: &Auth,
        url: &str,
    ) -> Result<T, JiraError> {
        let response = self.send(request, auth, url).await?;
        let status = response.status();
        if !status.is_success() {
            return Err(failure(status, response, auth, url).await);
        }
        response
            .json::<T>()
            .await
            .map_err(|err| JiraError::InvalidResponse {
                url: url.to_owned(),
                cause: err.to_string(),
            })
    }

    async fn send(
        &self,
        request: RequestBuilder,
        auth: &Auth,
        url: &str,
    ) -> Result<Response, JiraError> {
        let mut backoff = FIRST_BACKOFF;
        let mut attempt = 0;
        loop {
            let Some(attempt_request) = request.try_clone() else {
                return Err(JiraError::Client {
                    cause: format!("the request to {url} cannot be repeated"),
                });
            };
            // The answer of the last attempt is returned whatever its status, so a `429` or
            // `5xx` that outlasts the retries is reported as such: `retries + 1` requests.
            let last = attempt >= self.retries;
            let wait = match auth.apply(attempt_request).send().await {
                Ok(response) if last => return Ok(response),
                Ok(response) if response.status() == StatusCode::TOO_MANY_REQUESTS => {
                    retry_after(&response).unwrap_or(backoff)
                }
                Ok(response) if response.status().is_server_error() => backoff,
                Ok(response) => return Ok(response),
                Err(err) if last => return Err(unreachable(url, &err.to_string())),
                Err(_) => backoff,
            };
            attempt += 1;
            tokio::time::sleep(wait).await;
            backoff = backoff.saturating_mul(2).min(MAX_RETRY_AFTER);
        }
    }
}

/// The wait a `429` asks for, bounded.
fn retry_after(response: &Response) -> Option<Duration> {
    let seconds = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?;
    Some(Duration::from_secs(seconds).min(MAX_RETRY_AFTER))
}

/// A `401` is a refused credential on any call. A `403` is one only when checking the
/// credentials (see `JiraClient::check_credentials`); elsewhere it means no permission on
/// what was asked, such as a board.
async fn failure(status: StatusCode, response: Response, auth: &Auth, url: &str) -> JiraError {
    if status == StatusCode::UNAUTHORIZED {
        if let Some(variable) = auth.variable() {
            return JiraError::CredentialsRefused {
                variable: variable.to_owned(),
                status: status.as_u16(),
            };
        }
    }
    let body: Value = response.json().await.unwrap_or(Value::Null);
    JiraError::Rejected {
        status: status.as_u16(),
        url: url.to_owned(),
        messages: messages(&body),
    }
}

/// Jira's `errorMessages` and the values of `errors`.
fn messages(body: &Value) -> Vec<String> {
    let listed = body
        .get("errorMessages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let keyed = body
        .get("errors")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|map| map.values());
    listed
        .chain(keyed)
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn unreachable(url: &str, cause: &str) -> JiraError {
    JiraError::Unreachable {
        url: url.to_owned(),
        cause: cause.to_owned(),
    }
}
