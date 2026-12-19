//! Signing in with OpenID Connect: authorization code with PKCE through the browser, or the
//! device authorization flow, then refreshing the access token.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use crate::http::{Failure, Http};
use crate::session::{Session, now};
use crate::settings::secure_url;
use crate::{RemoteError, RemoteUrl};

/// The scopes asked for: an identity, and a refresh token.
const SCOPE: &str = "openid offline_access";
/// The grant of the device flow.
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// Longest pause between two questions to the token endpoint, whatever the provider asks.
const MAX_INTERVAL: u64 = 30;

/// Longest wait for a device code to be entered, whatever the provider says, in seconds.
const MAX_CODE_LIFETIME: u64 = 900;

/// Longest wait for the person to come back from the browser.
const BROWSER_WAIT: Duration = Duration::from_secs(300);

/// How `rulelink login` signs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// Open a browser on this machine.
    Browser,
    /// Show a URL and a code to enter on another device.
    Device,
}

/// The issuer and client a Remote names in its discovery document.
#[derive(Debug, Clone)]
pub(crate) struct Client {
    pub(crate) issuer: String,
    pub(crate) client_id: String,
}

/// The endpoints the issuer publishes.
struct Provider {
    authorization: Option<String>,
    token: String,
    device: Option<String>,
}

/// Fails the sign-in with `cause`.
type Fail<'a> = &'a dyn Fn(String) -> RemoteError;

async fn provider(http: &Http, client: &Client, fail: Fail<'_>) -> Result<Provider, RemoteError> {
    RemoteUrl::parse(&client.issuer).map_err(|why| {
        fail(format!(
            "the issuer `{}` cannot be used: {why}",
            client.issuer
        ))
    })?;
    let url = format!(
        "{}/.well-known/openid-configuration",
        client.issuer.trim_end_matches('/')
    );
    let found = http
        .get(&url)
        .await
        .map_err(|e| fail(format!("cannot read {url}: {e}")))?;
    // A provider that names another issuer could send the session elsewhere (RFC 8414).
    let named = found["issuer"].as_str().unwrap_or_default();
    if named.trim_end_matches('/') != client.issuer.trim_end_matches('/') {
        return Err(fail(format!(
            "{url} names the issuer `{named}`, not `{}`",
            client.issuer
        )));
    }
    let endpoint = |key: &str| -> Result<Option<String>, RemoteError> {
        found[key]
            .as_str()
            .map(|raw| {
                secure_url(raw)
                    .map(String::from)
                    .map_err(|why| fail(format!("the `{key}` of {url} cannot be used: {why}")))
            })
            .transpose()
    };
    Ok(Provider {
        authorization: endpoint("authorization_endpoint")?,
        token: endpoint("token_endpoint")?
            .ok_or_else(|| fail(format!("{url} has no `token_endpoint`")))?,
        device: endpoint("device_authorization_endpoint")?,
    })
}

/// Signs in, telling the person what to do through `show`.
pub(crate) async fn login(
    http: &Http,
    client: &Client,
    flow: Flow,
    show: &mut (dyn FnMut(&str) + Send),
    fail: Fail<'_>,
) -> Result<Session, RemoteError> {
    let provider = provider(http, client, fail).await?;
    let answer = match flow {
        Flow::Device => device(http, client, &provider, show, fail).await?,
        Flow::Browser => browser(http, client, &provider, show, fail).await?,
    };
    session_from(&answer, &provider.token, client, None, fail)
}

/// A fresh access token for `session`, or why there is none.
pub(crate) async fn refresh(http: &Http, session: &Session) -> Renewal {
    let answer = match ask_renewal(http, session).await {
        Ok(answer) => answer,
        Err(renewal) => return renewal,
    };
    let client = Client {
        issuer: String::new(),
        client_id: session.client_id.clone(),
    };
    let fail = |cause: String| RemoteError::Login {
        url: String::new(),
        cause,
    };
    session_from(
        &answer,
        &session.token_endpoint,
        &client,
        session.refresh_token.clone(),
        &fail,
    )
    .map_or_else(
        |error| {
            Renewal::Refused(match error {
                RemoteError::Login { cause, .. } => cause,
                other => other.to_string(),
            })
        },
        Renewal::Renewed,
    )
}

/// The identity provider's answer to a refresh of `session`, or why there is none.
async fn ask_renewal(http: &Http, session: &Session) -> Result<Value, Renewal> {
    let Some(refresh_token) = session.refresh_token.as_deref() else {
        return Err(Renewal::Refused(
            "the identity provider gave no refresh token".to_owned(),
        ));
    };
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", session.client_id.as_str()),
    ];
    http.form(&session.token_endpoint, &form)
        .await
        .map_err(|failure| match failure {
            Failure::Unreachable(cause) => Renewal::Unreachable(format!(
                "the identity provider at {} gives no answer: {cause}",
                session.token_endpoint
            )),
            // An identity provider that fails, is throttled, or answers with a page that is
            // not OAuth (a proxy's) is down, not refusing: the session may renew later.
            Failure::Refused { status, message } if status >= 500 || status == 429 => {
                Renewal::Unreachable(format!(
                    "the identity provider at {} fails (HTTP {status}: {message})",
                    session.token_endpoint
                ))
            }
            Failure::NotJson(cause) => Renewal::Unreachable(format!(
                "the identity provider at {} gives an answer that is not JSON ({cause})",
                session.token_endpoint
            )),
            other => Renewal::Refused(other.to_string()),
        })
}

/// What renewing an expired session gave.
#[derive(Debug)]
pub(crate) enum Renewal {
    /// A fresh session.
    Renewed(Session),
    /// The identity provider refused, or gave no usable answer: the session is over.
    Refused(String),
    /// The identity provider gives no answer: the session may still be renewed later.
    Unreachable(String),
}

fn session_from(
    answer: &Value,
    token_endpoint: &str,
    client: &Client,
    previous_refresh: Option<String>,
    fail: Fail<'_>,
) -> Result<Session, RemoteError> {
    let access_token = answer["access_token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            fail(refusal(
                answer,
                "the identity provider gave no access token",
            ))
        })?;
    Ok(Session {
        access_token: access_token.to_owned(),
        refresh_token: answer["refresh_token"]
            .as_str()
            .map(str::to_owned)
            .or(previous_refresh),
        expires_at: answer["expires_in"]
            .as_u64()
            .map(|s| now().saturating_add(s)),
        token_endpoint: token_endpoint.to_owned(),
        client_id: client.client_id.clone(),
    })
}

/// The OAuth error of `answer`, or `otherwise`.
fn refusal(answer: &Value, otherwise: &str) -> String {
    match (
        answer["error"].as_str(),
        answer["error_description"].as_str(),
    ) {
        (Some(code), Some(text)) => format!("the identity provider refused: {code} ({text})"),
        (Some(code), None) => format!("the identity provider refused: {code}"),
        _ => otherwise.to_owned(),
    }
}

async fn device(
    http: &Http,
    client: &Client,
    provider: &Provider,
    show: &mut (dyn FnMut(&str) + Send),
    fail: Fail<'_>,
) -> Result<Value, RemoteError> {
    let endpoint = provider.device.as_deref().ok_or_else(|| {
        fail(
            "the identity provider offers no device sign-in: run `rulelink login` without --device"
                .to_owned(),
        )
    })?;
    let form = [("client_id", client.client_id.as_str()), ("scope", SCOPE)];
    let grant = http
        .form(endpoint, &form)
        .await
        .map_err(|e| fail(format!("cannot start the device sign-in: {e}")))?;
    let (Some(code), Some(user_code), Some(uri)) = (
        grant["device_code"].as_str(),
        grant["user_code"].as_str(),
        grant["verification_uri"].as_str(),
    ) else {
        return Err(fail(refusal(
            &grant,
            "the device sign-in answer lacks a code or a URL",
        )));
    };
    show(&format!(
        "Open {uri} on any device and enter the code {user_code}."
    ));
    let form = [
        ("grant_type", DEVICE_GRANT),
        ("device_code", code),
        ("client_id", client.client_id.as_str()),
    ];
    poll(http, &provider.token, &form, &grant, fail).await
}

/// Asks the token endpoint at the pace `grant` sets until the person has signed in on the
/// other device, or the code expires.
async fn poll(
    http: &Http,
    token: &str,
    form: &[(&str, &str)],
    grant: &Value,
    fail: Fail<'_>,
) -> Result<Value, RemoteError> {
    let mut interval = grant["interval"]
        .as_u64()
        .unwrap_or(5)
        .clamp(1, MAX_INTERVAL);
    let lifetime = grant["expires_in"]
        .as_u64()
        .unwrap_or(600)
        .min(MAX_CODE_LIFETIME);
    let deadline = now().saturating_add(lifetime);
    loop {
        let answer = http
            .form(token, form)
            .await
            .map_err(|e| fail(format!("cannot read the device sign-in: {e}")))?;
        match answer["error"].as_str() {
            None => return Ok(answer),
            Some("authorization_pending") => {}
            Some("slow_down") => interval = (interval + 5).min(MAX_INTERVAL),
            Some(_) => return Err(fail(refusal(&answer, ""))),
        }
        if now() >= deadline {
            return Err(fail(
                "the code expired before you signed in: run `rulelink login --device` again"
                    .to_owned(),
            ));
        }
        tokio::time::sleep(Duration::from_secs(interval)).await;
    }
}

fn random() -> String {
    let mut bytes = [0u8; 32];
    // Without randomness there is no safe sign-in: the state and verifier would be guessable.
    getrandom::fill(&mut bytes).unwrap_or_else(|e| panic!("no randomness available: {e}"));
    URL_SAFE_NO_PAD.encode(bytes)
}

async fn browser(
    http: &Http,
    client: &Client,
    provider: &Provider,
    show: &mut (dyn FnMut(&str) + Send),
    fail: Fail<'_>,
) -> Result<Value, RemoteError> {
    let endpoint = provider.authorization.as_deref().ok_or_else(|| {
        fail(
            "the identity provider offers no browser sign-in: run `rulelink login --device`"
                .to_owned(),
        )
    })?;
    let (listener, redirect) = loopback()
        .await
        .map_err(|e| fail(format!("cannot wait for the browser on this machine: {e}")))?;
    let (state, verifier) = (random(), random());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let url = authorization_url(endpoint, client, &redirect, &state, &challenge).map_err(fail)?;
    show(&format!(
        "Opening {url} in your browser. If it does not open, open the URL yourself."
    ));
    open_browser(url.as_str());
    let code = tokio::time::timeout(BROWSER_WAIT, callback(&listener, &state))
        .await
        .map_err(|_| {
            fail(
                "no answer came from the browser in 5 minutes: run `rulelink login` again"
                    .to_owned(),
            )
        })?
        .map_err(fail)?;
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("client_id", client.client_id.as_str()),
        ("code_verifier", verifier.as_str()),
    ];
    http.form(&provider.token, &form)
        .await
        .map_err(|e| fail(format!("cannot exchange the code: {e}")))
}

/// A listener on a free port of this machine, and the address the browser comes back to.
async fn loopback() -> std::io::Result<(tokio::net::TcpListener, String)> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = listener.local_addr()?.port();
    Ok((listener, format!("http://127.0.0.1:{port}/callback")))
}

/// The page of the identity provider where the person signs in, asking for a code sent
/// back to `redirect`.
fn authorization_url(
    endpoint: &str,
    client: &Client,
    redirect: &str,
    state: &str,
    challenge: &str,
) -> Result<reqwest::Url, String> {
    let mut url = reqwest::Url::parse(endpoint)
        .map_err(|e| format!("the authorization endpoint `{endpoint}` is not a URL: {e}"))?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &client.client_id)
        .append_pair("redirect_uri", redirect)
        .append_pair("scope", SCOPE)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256");
    Ok(url)
}

/// Opens `url` in the default browser; nothing happens if there is none.
fn open_browser(url: &str) {
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    let _ = command
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// What the browser shows once it came back.
const PAGE: &str = "You can close this window and go back to the terminal.";

/// Answers the browser; it does not matter if it went away.
async fn respond(stream: &mut tokio::net::TcpStream, status: &str, body: &str) {
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(answer.as_bytes()).await;
}

/// Waits for the browser to come back to the loopback address, and returns the code of an
/// answer whose `state` is `expected`.
async fn callback(listener: &tokio::net::TcpListener, expected: &str) -> Result<String, String> {
    loop {
        let (mut stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let mut buffer = vec![0u8; 8192];
        let read = stream.read(&mut buffer).await.map_err(|e| e.to_string())?;
        let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
        let target = request.split_whitespace().nth(1).unwrap_or_default();
        let Ok(url) = reqwest::Url::parse(&format!("http://127.0.0.1{target}")) else {
            continue;
        };
        if url.path() != "/callback" {
            respond(&mut stream, "404 Not Found", "").await;
            continue;
        }
        let get = |key: &str| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
        };
        respond(&mut stream, "200 OK", PAGE).await;
        if get("state").as_deref() != Some(expected) {
            return Err(
                "the browser came back with another sign-in: run `rulelink login` again".to_owned(),
            );
        }
        if let Some(error) = get("error") {
            return Err(format!("the identity provider refused: {error}"));
        }
        return get("code").ok_or_else(|| "the browser came back without a code".to_owned());
    }
}
