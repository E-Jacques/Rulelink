//! Remote adapter: a server that follows Rulelink's Remote contract
//! (`schemas/remote.openapi.json`) holds the Rules, the levels and the results of a project.
//! See ADR-0009 and the Remote section of the public documentation.
//!
//! [`connect`] reads the discovery document, finds the credentials and reads the state, or,
//! when the Remote cannot be reached, the last state kept in the user's cache folder. The
//! [`Remote`] it returns writes through the Remote and keeps the cache up to date.

mod auth;
mod error;
mod folders;
mod http;
mod oidc;
mod session;
mod settings;
mod state;

use async_trait::async_trait;
use reqwest::Method;
use rulelink_adapter_sdk::{Candidate, CandidateReceiver, Received, ReceivedAs, RecipeError};
use rulelink_model::{Rule, RuleDraft, RuleId, RuleStatus};
use serde_json::{Value, json};

pub use auth::CredentialSource;
pub use error::{Operation, RemoteError};
pub use oidc::Flow;
pub use settings::{
    Name, ProjectSetting, RemoteConfig, RemoteSettings, RemoteUrl, TenantSetting, UrlSetting,
};
pub use state::Snapshot;

use auth::Credentials;
use http::{Failure, Http};
use state::Cache;

/// The only version of the contract this version speaks.
const CONTRACT: u64 = 1;

/// What a command should know about how the Remote was used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// The Remote could not be reached: the state comes from the cache.
    Cached {
        /// The Remote.
        url: String,
        /// The network failure.
        cause: String,
        /// When the state was read from the Remote, RFC 3339.
        read_at: String,
    },
    /// The Remote sets the level of a Finding this version does not know; it is ignored.
    UnknownFinding {
        /// The Remote.
        url: String,
        /// The Finding name.
        name: String,
    },
    /// Which credentials were used; only worth showing when asked for.
    Authenticated {
        /// The Remote.
        url: String,
        /// Where the token came from.
        source: CredentialSource,
    },
}

impl Notice {
    /// Whether it only answers a question the person asked (`--verbose`).
    #[must_use]
    pub fn is_verbose(&self) -> bool {
        matches!(self, Self::Authenticated { .. })
    }
}

impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cached {
                url,
                cause,
                read_at,
            } => write!(
                f,
                "the Remote {url} cannot be reached ({cause}); using the Rules and levels read on {read_at}"
            ),
            Self::UnknownFinding { url, name } => write!(
                f,
                "the Remote {url} sets the level of `{name}`, a Finding this version of Rulelink does not know: it is ignored; update Rulelink to use it"
            ),
            Self::Authenticated { url, source } => {
                write!(f, "authenticated to the Remote {url} with {source}")
            }
        }
    }
}

/// A Remote, with the credentials of this command.
#[derive(Debug)]
pub struct Remote {
    settings: RemoteSettings,
    http: Http,
    cache: Cache,
    /// The credentials, or why the Remote could not be reached when connecting.
    credentials: Result<Credentials, String>,
}

/// What [`connect`] gives.
#[derive(Debug)]
pub struct Connected {
    /// The Remote, to write through.
    pub remote: Remote,
    /// The state read.
    pub snapshot: Snapshot,
    /// What the command should tell the person.
    pub notices: Vec<Notice>,
}

/// Reads the state of the project `settings` names: from the Remote, which also refreshes
/// the cache, or from the cache when the Remote cannot be reached.
///
/// # Errors
/// [`RemoteError::NoState`] when the Remote cannot be reached and nothing is cached;
/// [`RemoteError::Unauthenticated`] without credentials or with refused ones;
/// [`RemoteError::Unsupported`] for a contract, a level or a field this version cannot read;
/// otherwise the Remote's refusal.
pub async fn connect(settings: RemoteSettings) -> Result<Connected, RemoteError> {
    let http = client(&settings)?;
    let cache = Cache::of(&settings);
    let url = settings.url.to_string();
    let (snapshot, credentials, first) = match read_online(&http, &settings).await {
        Ok((credentials, state)) => {
            let snapshot = state::parse(&url, &state)?;
            cache.keep(&state);
            let first = Notice::Authenticated {
                url: url.clone(),
                source: credentials.source,
            };
            (snapshot, Ok(credentials), first)
        }
        Err(Fetch::Failed(error)) => return Err(error),
        Err(Fetch::Unreachable(cause)) => {
            let (snapshot, first) = from_cache(&cache, &settings, &cause)?;
            (snapshot, Err(cause), first)
        }
    };
    let notices = std::iter::once(first)
        .chain(unknown(&url, &snapshot))
        .collect();
    Ok(Connected {
        remote: Remote {
            settings,
            http,
            cache,
            credentials,
        },
        snapshot,
        notices,
    })
}

/// Whether somebody chose to use the Remote `settings` names on this machine: its state was
/// read for this project before, `RULELINK_TOKEN` is given for it, or there is a session of
/// `rulelink login`. Contacts nothing.
#[must_use]
pub fn is_known(settings: &RemoteSettings) -> bool {
    Cache::of(settings).read(settings.url.as_str()).is_some() || auth::is_chosen(settings)
}

/// The HTTP client for the Remote `settings` names.
fn client(settings: &RemoteSettings) -> Result<Http, RemoteError> {
    Http::new().map_err(|cause| RemoteError::Unreachable {
        url: settings.url.to_string(),
        operation: Operation::Discover,
        cause,
    })
}

/// The state read last time, when the Remote cannot be reached for `cause`.
fn from_cache(
    cache: &Cache,
    settings: &RemoteSettings,
    cause: &str,
) -> Result<(Snapshot, Notice), RemoteError> {
    let url = settings.url.to_string();
    let cached = cache.read(&url).ok_or_else(|| RemoteError::NoState {
        url: url.clone(),
        project: settings.project_path(),
        cause: cause.to_owned(),
    })??;
    let notice = Notice::Cached {
        url,
        cause: cause.to_owned(),
        read_at: cached.read_at,
    };
    Ok((cached.snapshot, notice))
}

/// Finds the credentials and reads the state from the Remote itself.
async fn read_online(
    http: &Http,
    settings: &RemoteSettings,
) -> Result<(Credentials, Value), Fetch> {
    let discovery = discover(http, settings).await?;
    let ssh = discovery["ssh"]["address"].as_str();
    let credentials = auth::find(http, settings, ssh).await?;
    let state = request(
        http,
        settings,
        &credentials,
        Method::GET,
        &["state"],
        None,
        Operation::ReadState,
    )
    .await?;
    Ok((credentials, state))
}

fn unknown(url: &str, snapshot: &Snapshot) -> impl Iterator<Item = Notice> {
    let url = url.to_owned();
    snapshot
        .unknown_findings
        .clone()
        .into_iter()
        .map(move |name| Notice::UnknownFinding {
            url: url.clone(),
            name,
        })
}

/// Why reading the state failed: the cache can stand in only for the first.
enum Fetch {
    Unreachable(String),
    Failed(RemoteError),
}

impl From<RemoteError> for Fetch {
    fn from(error: RemoteError) -> Self {
        match error {
            RemoteError::Unreachable { cause, .. } => Self::Unreachable(cause),
            other => Self::Failed(other),
        }
    }
}

/// Reads the discovery document and checks the contract version.
async fn discover(http: &Http, settings: &RemoteSettings) -> Result<Value, RemoteError> {
    let url = settings.url.join(&[".well-known", "rulelink"]);
    let found = http
        .json(Method::GET, url, None, None)
        .await
        .map_err(|f| f.named(settings.url.as_str(), Operation::Discover))?;
    match found["contract"].as_u64() {
        Some(CONTRACT) => Ok(found),
        Some(other) => Err(RemoteError::Unsupported {
            url: settings.url.to_string(),
            detail: format!(
                "version {other} of the Remote contract, where this version speaks {CONTRACT}"
            ),
        }),
        None => Err(RemoteError::Unsupported {
            url: settings.url.to_string(),
            detail: "a discovery document without a `contract` version".to_owned(),
        }),
    }
}

/// Sends one authenticated request about the project.
async fn request(
    http: &Http,
    settings: &RemoteSettings,
    credentials: &Credentials,
    method: Method,
    route: &[&str],
    body: Option<&Value>,
    operation: Operation,
) -> Result<Value, RemoteError> {
    let mut segments = vec![
        "v1",
        "tenants",
        settings.tenant.as_str(),
        "projects",
        settings.project.as_str(),
    ];
    segments.extend_from_slice(route);
    http.json(
        method,
        settings.url.join(&segments),
        Some(&credentials.token),
        body,
    )
    .await
    .map_err(|failure: Failure| failure.named(settings.url.as_str(), operation))
}

impl Remote {
    /// The Remote, Tenant and project.
    #[must_use]
    pub fn settings(&self) -> &RemoteSettings {
        &self.settings
    }

    async fn send(
        &self,
        method: Method,
        route: &[&str],
        body: &Value,
        operation: Operation,
    ) -> Result<Value, RemoteError> {
        let credentials = self
            .credentials
            .as_ref()
            .map_err(|cause| RemoteError::Unreachable {
                url: self.settings.url.to_string(),
                operation: operation.clone(),
                cause: cause.clone(),
            })?;
        request(
            &self.http,
            &self.settings,
            credentials,
            method,
            route,
            Some(body),
            operation,
        )
        .await
    }

    /// Reads the state again and keeps it in the cache, so that the next command, even
    /// offline, sees what this one wrote. A failure leaves the old cache.
    async fn refresh_cache(&self) {
        if let Ok(credentials) = &self.credentials {
            if let Ok(state) = request(
                &self.http,
                &self.settings,
                credentials,
                Method::GET,
                &["state"],
                None,
                Operation::ReadState,
            )
            .await
            {
                if state::parse(self.settings.url.as_str(), &state).is_ok() {
                    self.cache.keep(&state);
                }
            }
        }
    }

    fn stored(&self, answer: &Value, operation: &Operation) -> Result<Rule, RemoteError> {
        serde_json::from_value(answer["rule"].clone()).map_err(|e| RemoteError::Unsupported {
            url: self.settings.url.to_string(),
            detail: format!("a Rule this version cannot read in the answer to {operation} ({e})"),
        })
    }

    /// Creates `draft` as a `proposed` Rule; the Remote allocates its Identifier.
    ///
    /// # Errors
    /// The Remote's refusal or failure.
    pub async fn create_rule(&self, draft: RuleDraft) -> Result<Rule, RemoteError> {
        let body = json!({"rule": draft_json(draft)});
        let answer = self
            .send(Method::POST, &["rules"], &body, Operation::CreateRule)
            .await?;
        let rule = self.stored(&answer, &Operation::CreateRule)?;
        if rule.status != RuleStatus::Proposed {
            return Err(self.unsupported(format!(
                "a new Rule {} that is {}, not proposed",
                rule.id, rule.status
            )));
        }
        self.refresh_cache().await;
        Ok(rule)
    }

    /// Replaces the Rule with the Identifier of `rule`.
    ///
    /// # Errors
    /// The Remote's refusal or failure.
    pub async fn replace_rule(&self, rule: &Rule) -> Result<Rule, RemoteError> {
        let operation = Operation::ReplaceRule(rule.id.to_string());
        let body = json!({"rule": rule});
        let answer = self
            .send(
                Method::PUT,
                &["rules", &rule.id.0],
                &body,
                operation.clone(),
            )
            .await?;
        let stored = self.stored(&answer, &operation)?;
        if stored.id != rule.id {
            return Err(self.unsupported(format!(
                "the Rule {} in the answer to {operation}",
                stored.id
            )));
        }
        self.refresh_cache().await;
        Ok(stored)
    }

    /// Sends the report of a `check`, the SHA of the last commit and whether a scanned file
    /// is not committed.
    ///
    /// # Errors
    /// The Remote's refusal or failure: the caller only warns.
    pub async fn send_result(
        &self,
        report: &impl serde::Serialize,
        commit: Option<&str>,
        uncommitted: bool,
    ) -> Result<(), RemoteError> {
        let body = json!({"report": report, "commit": commit, "uncommitted": uncommitted});
        self.send(Method::POST, &["results"], &body, Operation::SendResult)
            .await
            .map(|_| ())
    }

    fn unsupported(&self, detail: String) -> RemoteError {
        RemoteError::Unsupported {
            url: self.settings.url.to_string(),
            detail,
        }
    }

    async fn candidates(&self, candidates: Vec<Candidate>) -> Result<Vec<Received>, RemoteError> {
        let sent: Vec<Value> = candidates
            .iter()
            .map(|c| json!({"label": c.label, "rule": draft_json(c.draft.clone())}))
            .collect();
        let body = json!({"candidates": sent});
        let answer = self
            .send(
                Method::POST,
                &["candidates"],
                &body,
                Operation::SendCandidates,
            )
            .await?;
        let results = answer["results"].as_array().cloned().unwrap_or_default();
        if results.len() != candidates.len() {
            return Err(self.unsupported(format!(
                "{} results for {} candidate Rules",
                results.len(),
                candidates.len()
            )));
        }
        let received = results
            .iter()
            .zip(&candidates)
            .map(|(result, candidate)| self.received(result, candidate))
            .collect::<Result<Vec<_>, _>>()?;
        self.refresh_cache().await;
        Ok(received)
    }

    /// What the Remote did with `candidate`: one Identifier, created or already holding the
    /// same statement.
    fn received(&self, result: &Value, candidate: &Candidate) -> Result<Received, RemoteError> {
        let refused = |detail: String| {
            self.unsupported(format!("a result for `{}` {detail}", candidate.label))
        };
        let id = |key: &'static str| {
            result[key]
                .as_str()
                .map(|raw| RuleId::parse(raw, key).map_err(|e| refused(format!("with {e}"))))
                .transpose()
        };
        let outcome = match (id("created")?, id("duplicate_of")?) {
            (Some(id), None) => ReceivedAs::Created(id),
            (None, Some(id)) => ReceivedAs::DuplicateOf(id),
            _ => {
                return Err(refused(
                    "without exactly one of `created` and `duplicate_of`".to_owned(),
                ));
            }
        };
        Ok(Received {
            label: candidate.label.clone(),
            title: candidate.draft.title().to_owned(),
            outcome,
        })
    }
}

#[async_trait]
impl CandidateReceiver for Remote {
    async fn receive(&self, candidates: Vec<Candidate>) -> Result<Vec<Received>, RecipeError> {
        self.candidates(candidates)
            .await
            .map_err(|e| RecipeError::Service(e.to_string()))
    }
}

/// `draft` as the contract's `Draft`: a Rule without Identifier or status.
fn draft_json(draft: RuleDraft) -> Value {
    let mut value = json!(draft.into_proposed(RuleId(String::new())));
    if let Value::Object(map) = &mut value {
        map.remove("id");
        map.remove("status");
    }
    value
}

/// Signs in to the Remote `settings` names, and keeps the session.
///
/// # Errors
/// [`RemoteError::Login`] when the Remote offers no OpenID Connect or the sign-in fails;
/// [`RemoteError::Session`] when the session cannot be kept; the Remote's failure to answer
/// its discovery document.
pub async fn login(
    settings: &RemoteSettings,
    flow: Flow,
    show: &mut (dyn FnMut(&str) + Send),
) -> Result<(), RemoteError> {
    let http = client(settings)?;
    let store = session::Store::of(settings)?;
    let url = settings.url.to_string();
    let fail = |cause: String| RemoteError::Login {
        url: url.clone(),
        cause,
    };
    let discovery = discover(&http, settings).await?;
    let (Some(issuer), Some(client_id)) = (
        discovery["oidc"]["issuer"].as_str(),
        discovery["oidc"]["client_id"].as_str(),
    ) else {
        return Err(fail(
            "the Remote offers no sign-in with OpenID Connect: use an SSH key it knows, or a token in RULELINK_TOKEN".to_owned(),
        ));
    };
    let client = oidc::Client {
        issuer: issuer.to_owned(),
        client_id: client_id.to_owned(),
    };
    let session = oidc::login(&http, &client, flow, show, &fail).await?;
    store.save(&session)
}

/// Forgets the session of the Remote and Tenant `settings` names. Contacts nothing. Returns
/// whether there was one.
///
/// # Errors
/// [`RemoteError::Session`] when it cannot be removed; [`RemoteError::SessionStore`] for an
/// unknown `RULELINK_SESSION_STORE`.
pub fn logout(settings: &RemoteSettings) -> Result<bool, RemoteError> {
    session::Store::of(settings)?.delete()
}
