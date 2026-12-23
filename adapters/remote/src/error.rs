//! What can go wrong with a Remote. Each message names the Remote, what failed and what to do.

/// What a request to the Remote was for, as output names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    /// `GET /.well-known/rulelink`.
    Discover,
    /// `GET …/state`.
    ReadState,
    /// `POST …/rules`.
    CreateRule,
    /// `PUT …/rules/{id}`.
    ReplaceRule(String),
    /// `POST …/candidates`.
    SendCandidates,
    /// `POST …/results`.
    SendResult,
}

impl std::fmt::Display for Operation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Discover => f.write_str("describing itself (/.well-known/rulelink)"),
            Self::ReadState => f.write_str("reading the Rules and levels"),
            Self::CreateRule => f.write_str("creating a Rule"),
            Self::ReplaceRule(id) => write!(f, "changing {id}"),
            Self::SendCandidates => f.write_str("receiving candidate Rules"),
            Self::SendResult => f.write_str("receiving the report of check"),
        }
    }
}

/// A failure of the Remote, or of signing in to it. Every variant is a Remote error for the
/// application (exit code 4), but [`Session`](Self::Session),
/// [`SessionStore`](Self::SessionStore), [`TokenScope`](Self::TokenScope) and
/// [`IdentityScope`](Self::IdentityScope).
#[derive(Debug, thiserror::Error)]
pub enum RemoteError {
    /// The Remote cannot be reached, for an operation the cache cannot stand in for.
    #[error(
        "the Remote {url} cannot be reached while {operation} ({cause}): connect to the network and run the command again"
    )]
    Unreachable {
        /// The Remote.
        url: String,
        /// What was asked.
        operation: Operation,
        /// The network failure.
        cause: String,
    },
    /// The Remote cannot be reached and no state was read before.
    #[error(
        "the Remote {url} cannot be reached ({cause}) and no state of {project} has been read on this machine yet: connect to the network and run the command again"
    )]
    NoState {
        /// The Remote.
        url: String,
        /// `tenant/project`.
        project: String,
        /// The network failure.
        cause: String,
    },
    /// No credentials, or the Remote refused them.
    #[error(
        "the Remote {url} {cause}: authenticate with `rulelink login`, with an SSH key the Remote knows, with a token in RULELINK_TOKEN, or in CI with the identity of the job (the permission `id-token: write` on GitHub Actions, RULELINK_ID_TOKEN elsewhere)"
    )]
    Unauthenticated {
        /// The Remote.
        url: String,
        /// What went wrong, after the URL.
        cause: String,
    },
    /// The Remote does not do what was asked.
    #[error(
        "the Remote {url} does not implement {operation}: ask its administrator, or do it on the Remote itself"
    )]
    NotImplemented {
        /// The Remote.
        url: String,
        /// What was asked.
        operation: Operation,
    },
    /// The Remote refused the request, or failed.
    #[error("the Remote {url} refused {operation} (HTTP {status}): {message}")]
    Refused {
        /// The Remote.
        url: String,
        /// What was asked.
        operation: Operation,
        /// The HTTP status.
        status: u16,
        /// The Remote's own message, or the reason of the status.
        message: String,
    },
    /// The Remote sent something this version cannot understand.
    #[error(
        "the Remote {url} sends {detail}, which this version of Rulelink cannot understand: update Rulelink, or ask the administrator of the Remote"
    )]
    Unsupported {
        /// The Remote.
        url: String,
        /// What it sent.
        detail: String,
    },
    /// Signing in failed, or the Remote offers no way to sign in this way.
    #[error("cannot sign in to {url}: {cause}")]
    Login {
        /// The Remote.
        url: String,
        /// Why.
        cause: String,
    },
    /// The session could not be read, kept or removed.
    #[error("the session of {url} cannot be {action}: {cause}")]
    Session {
        /// The Remote.
        url: String,
        /// `read`, `kept` or `removed`.
        action: &'static str,
        /// Why.
        cause: String,
    },
    /// `RULELINK_TOKEN` is set, but `RULELINK_TOKEN_URL` does not name this Remote: the token
    /// was not given for it, and is not sent.
    #[error(
        "RULELINK_TOKEN is set, but RULELINK_TOKEN_URL {scope}, not the Remote {url} that rulelink.toml names: the token is sent only to the Remote RULELINK_TOKEN_URL names. Set RULELINK_TOKEN_URL to {url} if the token was issued for it, or unset RULELINK_TOKEN"
    )]
    TokenScope {
        /// The Remote `rulelink.toml` names.
        url: String,
        /// What `RULELINK_TOKEN_URL` says: `is not set`, `is not a valid URL` or `names …`.
        scope: String,
    },
    /// `RULELINK_ID_TOKEN` is set, but was not issued for this Remote alone: it is not sent.
    #[error(
        "RULELINK_ID_TOKEN {scope}, and it is sent only to the Remote that is its one audience: make your CI issue it for the audience {url} if rulelink.toml names the right Remote, or unset RULELINK_ID_TOKEN"
    )]
    IdentityScope {
        /// The Remote `rulelink.toml` names.
        url: String,
        /// What is wrong with the token: `is for the audience …`, `is not a JSON Web Token`…
        scope: String,
    },
    /// `RULELINK_SESSION_STORE` holds an unknown value.
    #[error("{variable} is `{value}`: set it to `keychain` or `file`, or leave it unset")]
    SessionStore {
        /// The variable.
        variable: &'static str,
        /// Its value.
        value: String,
    },
}
