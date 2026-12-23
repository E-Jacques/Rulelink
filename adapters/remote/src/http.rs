//! Requests to a Remote and to an identity provider: JSON in, JSON out, and the Remote's
//! error format.

use std::time::Duration;

use reqwest::{Method, StatusCode};
use serde_json::Value;

use crate::{Operation, RemoteError};

/// Longest wait for one answer.
const TIMEOUT: Duration = Duration::from_secs(30);
/// Longest wait to open a connection: a Remote that is down is found out quickly.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// A bearer token. Never printed.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Token(pub(crate) String);

impl Token {
    /// The token in `value`, if it is a text that is not blank and can be sent in a header.
    pub(crate) fn from_json(value: &Value) -> Option<Self> {
        let token = value.as_str()?.trim();
        let sendable = !token.is_empty() && token.chars().all(|c| c.is_ascii_graphic());
        sendable.then(|| Self(token.to_owned()))
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(..)")
    }
}

/// Why a request failed, before it is named for the user.
#[derive(Debug)]
pub(crate) enum Failure {
    /// No answer, or `502`, `503` or `504`: the cache may stand in.
    Unreachable(String),
    /// `401`.
    Unauthenticated(String),
    /// `501`.
    NotImplemented,
    /// Another error status.
    Refused { status: u16, message: String },
    /// An answer that is not JSON.
    NotJson(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(cause) => write!(f, "no answer ({cause})"),
            Self::Unauthenticated(message) => write!(f, "HTTP 401: {message}"),
            Self::NotImplemented => f.write_str("HTTP 501: not implemented"),
            Self::Refused { status, message } => write!(f, "HTTP {status}: {message}"),
            Self::NotJson(cause) => write!(f, "an answer that is not JSON ({cause})"),
        }
    }
}

impl Failure {
    /// Whether the server is down rather than refusing: it gives no answer, fails, is
    /// throttled, or answers with a page that is not JSON (a proxy's). Asking later may work.
    pub(crate) fn is_down(&self) -> bool {
        match self {
            Self::Unreachable(_) | Self::NotJson(_) => true,
            Self::Refused { status, .. } => *status >= 500 || *status == 429,
            Self::Unauthenticated(_) | Self::NotImplemented => false,
        }
    }

    /// The error for the user, about `operation` on the Remote `url`.
    pub(crate) fn named(self, url: &str, operation: Operation) -> RemoteError {
        let url = url.to_owned();
        match self {
            Self::Unreachable(cause) => RemoteError::Unreachable {
                url,
                operation,
                cause,
            },
            Self::Unauthenticated(message) => RemoteError::Unauthenticated {
                url,
                cause: format!("refused the credentials ({message})"),
            },
            Self::NotImplemented => RemoteError::NotImplemented { url, operation },
            Self::Refused { status, message } => RemoteError::Refused {
                url,
                operation,
                status,
                message,
            },
            Self::NotJson(cause) => RemoteError::Unsupported {
                url,
                detail: format!("an answer to {operation} that is not JSON ({cause})"),
            },
        }
    }
}

/// The HTTP client.
#[derive(Debug, Clone)]
pub(crate) struct Http(reqwest::Client);

impl Http {
    /// # Errors
    /// The cause, when the client cannot be built (a broken TLS setup of the machine). No
    /// client without these settings is ever used: it would follow redirects with the token.
    pub(crate) fn new() -> Result<Self, String> {
        reqwest::Client::builder()
            .timeout(TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .user_agent(concat!("rulelink/", env!("CARGO_PKG_VERSION")))
            // A redirect could carry the token to another host.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map(Self)
            .map_err(|e| format!("the HTTP client cannot be set up: {e}"))
    }

    /// Sends `body` (if any) as JSON with `token` (if any), and reads a JSON answer;
    /// `Value::Null` for an empty one.
    pub(crate) async fn json(
        &self,
        method: Method,
        url: reqwest::Url,
        token: Option<&Token>,
        body: Option<&Value>,
    ) -> Result<Value, Failure> {
        let mut request = self.0.request(method, url);
        if let Some(Token(token)) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        read(request.send().await).await
    }

    /// Posts `form`, as an identity provider expects, and reads its JSON answer. An OAuth
    /// error answer (`400` with `error`) is returned as the answer, for the caller to read.
    pub(crate) async fn form(&self, url: &str, form: &[(&str, &str)]) -> Result<Value, Failure> {
        let response = self.0.post(url).form(form).send().await;
        match response {
            Ok(r)
                if r.status() == StatusCode::BAD_REQUEST
                    || r.status() == StatusCode::UNAUTHORIZED =>
            {
                r.json().await.map_err(|e| Failure::NotJson(e.to_string()))
            }
            other => read(other).await,
        }
    }

    /// `GET url` without credentials.
    pub(crate) async fn get(&self, url: &str) -> Result<Value, Failure> {
        read(self.0.get(url).send().await).await
    }
}

#[cfg(test)]
impl Http {
    /// A client that ignores the proxy of the machine, for a server on this machine.
    pub(crate) fn direct() -> Self {
        let client = reqwest::Client::builder().no_proxy().build();
        Self(client.expect("client"))
    }
}

/// Longest part of a server's own error message that is shown, in characters.
const MESSAGE_LIMIT: usize = 300;

/// A server's message as one line of at most [`MESSAGE_LIMIT`] characters: it ends up in an
/// error that keeps its line breaks.
pub(crate) fn bounded(message: &str) -> String {
    let line: String = message
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MESSAGE_LIMIT)
        .collect();
    if message.chars().count() > MESSAGE_LIMIT {
        format!("{line}…")
    } else {
        line
    }
}

/// The OAuth error `answer` holds, if it is one: its code, and its description if it has one.
/// Or the message of an error in the Remote's own format.
pub(crate) fn oauth_error(answer: &Value) -> Option<String> {
    if let Some(message) = answer["error"]["message"].as_str() {
        return Some(bounded(message));
    }
    let code = bounded(answer["error"].as_str()?);
    Some(match answer["error_description"].as_str() {
        Some(text) => format!("{code} ({})", bounded(text)),
        None => code,
    })
}

async fn read(sent: Result<reqwest::Response, reqwest::Error>) -> Result<Value, Failure> {
    let response = sent.map_err(|e| Failure::Unreachable(cause(&e)))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| Failure::Unreachable(cause(&e)))?;
    if status.is_success() {
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        return serde_json::from_str(&text).map_err(|e| Failure::NotJson(e.to_string()));
    }
    let message = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|body| body["error"]["message"].as_str().map(bounded))
        .unwrap_or_else(|| status.canonical_reason().unwrap_or("error").to_owned());
    Err(match status {
        StatusCode::UNAUTHORIZED => Failure::Unauthenticated(message),
        StatusCode::NOT_IMPLEMENTED => Failure::NotImplemented,
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT => {
            Failure::Unreachable(format!("HTTP {}: {message}", status.as_u16()))
        }
        _ => Failure::Refused {
            status: status.as_u16(),
            message,
        },
    })
}

/// The deepest cause of a network failure, which says what happened (`connection refused`).
fn cause(error: &reqwest::Error) -> String {
    let mut deepest: &dyn std::error::Error = error;
    while let Some(next) = deepest.source() {
        deepest = next;
    }
    if error.is_timeout() {
        "no answer in time".to_owned()
    } else {
        deepest.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_message_is_one_bounded_line() {
        assert_eq!(bounded("no\nway\u{1b}"), "no way ");
        let long = "x".repeat(MESSAGE_LIMIT + 5);
        let shown = bounded(&long);
        assert_eq!(shown.chars().count(), MESSAGE_LIMIT + 1);
        assert!(shown.ends_with('…'));
    }
}
