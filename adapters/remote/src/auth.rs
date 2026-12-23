//! Which credentials a command uses: those of the first provider of [`providers`] that has
//! some. A provider is one way to authenticate; to add one, write its type and put it in
//! that list.

mod job_identity;
mod login_session;
mod ssh_key;
mod token_variable;

use async_trait::async_trait;
use serde_json::Value;

use crate::environment::Environment;
use crate::http::{Http, Token};
use crate::{Fetch, RemoteError, RemoteSettings};

use job_identity::JobIdentity;
use login_session::LoginSession;
use ssh_key::SshKey;
use token_variable::TokenVariable;

/// Where the credentials of a command come from, as output names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CredentialSource(&'static str);

impl std::fmt::Display for CredentialSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

/// A token and where it comes from.
#[derive(Debug, Clone)]
pub(crate) struct Credentials {
    pub(crate) token: Token,
    pub(crate) source: CredentialSource,
}

/// One way to authenticate to a Remote.
#[async_trait]
pub(crate) trait CredentialProvider: Send + Sync {
    /// The credentials it has for the Remote `settings` names, or why it has none.
    async fn credentials(&self, settings: &RemoteSettings) -> Outcome;
}

/// What a provider gives.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// Credentials: no other provider is asked.
    Found(Credentials),
    /// None: the next provider is asked.
    Absent,
    /// Credentials that do not serve (expired, or refused by the service that
    /// issues them), and why: a clause that names them,
    /// for the error when no other provider serves. The next provider is asked.
    Unusable(String),
    /// Credentials that need a service which gives no answer, and why. The next provider is
    /// asked; if none serves, the cache stands in, as when the Remote gives no answer.
    Unreachable(String),
    /// A mistake the person must correct: no other provider is asked.
    Refused(RemoteError),
}

/// Every provider, in the order they are asked.
pub(crate) fn providers<'a>(
    http: &'a Http,
    environment: &'a Environment,
    discovery: &'a Value,
) -> Vec<Box<dyn CredentialProvider + 'a>> {
    vec![
        Box::new(TokenVariable { environment }),
        // After the token, which someone set on purpose: a CI may give an identity to every job.
        Box::new(JobIdentity {
            http,
            environment,
            endpoint: &discovery["oidc"]["token_exchange"],
        }),
        Box::new(LoginSession { http, environment }),
        Box::new(SshKey {
            address: discovery["ssh"]["address"].as_str(),
        }),
    ]
}

/// The credentials of the first of `providers` that has some.
///
/// # Errors
/// The error of a provider that refuses; [`Fetch::Unreachable`] when none serves and one
/// could not be reached; else [`RemoteError::Unauthenticated`].
pub(crate) async fn find(
    providers: &[Box<dyn CredentialProvider + '_>],
    settings: &RemoteSettings,
) -> Result<Credentials, Fetch> {
    let (mut unusable, mut unreachable) = (Vec::new(), None);
    for provider in providers {
        match provider.credentials(settings).await {
            Outcome::Found(credentials) => return Ok(credentials),
            Outcome::Refused(error) => return Err(Fetch::Failed(error)),
            Outcome::Absent => {}
            Outcome::Unusable(cause) => unusable.push(cause),
            Outcome::Unreachable(cause) => unreachable = unreachable.or(Some(cause)),
        }
    }
    if let Some(cause) = unreachable {
        return Err(Fetch::Unreachable(cause));
    }
    let cause = if unusable.is_empty() {
        "needs credentials and none were found".to_owned()
    } else {
        // All of them: a CI may give every job an identity, which says nothing of the session.
        let causes = unusable.join("; ");
        format!("needs credentials: {causes}, and no other credentials were found")
    };
    Err(Fetch::Failed(RemoteError::Unauthenticated {
        url: settings.url.to_string(),
        cause,
    }))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use serde_json::json;

    use super::*;
    use crate::RemoteUrl;
    use crate::session::{Session, Store};

    pub(super) fn settings(url: &str) -> RemoteSettings {
        RemoteSettings {
            url: RemoteUrl::parse(url).expect("url"),
            tenant: crate::Name::parse("acme").expect("tenant"),
            project: crate::Name::parse("payments").expect("project"),
        }
    }

    /// An environment whose user folders are in `folder`, that keeps sessions in a file, with
    /// `more` variables.
    pub(super) fn home(folder: &std::path::Path, more: &[(&str, &str)]) -> Environment {
        let folder = folder.to_str().expect("utf-8");
        let mut variables = vec![
            ("HOME", folder),
            ("APPDATA", folder),
            ("RULELINK_SESSION_STORE", "file"),
        ];
        variables.extend_from_slice(more);
        Environment::of(&variables)
    }

    /// A provider that gives its outcome once, and records that it was asked.
    struct Fake<'a> {
        outcome: Mutex<Option<Outcome>>,
        asked: &'a AtomicBool,
    }

    #[async_trait]
    impl CredentialProvider for Fake<'_> {
        async fn credentials(&self, _: &RemoteSettings) -> Outcome {
            self.asked.store(true, Ordering::Relaxed);
            let outcome = self.outcome.lock().expect("lock").take();
            outcome.expect("asked once")
        }
    }

    /// What [`find`] gives for providers with `outcomes`, and how many of them were asked.
    async fn find_among(outcomes: Vec<Outcome>) -> (Result<Credentials, Fetch>, usize) {
        let asked: Vec<AtomicBool> = outcomes.iter().map(|_| AtomicBool::new(false)).collect();
        let providers: Vec<Box<dyn CredentialProvider + '_>> = outcomes
            .into_iter()
            .zip(&asked)
            .map(|(outcome, asked)| {
                let outcome = Mutex::new(Some(outcome));
                Box::new(Fake { outcome, asked }) as Box<dyn CredentialProvider + '_>
            })
            .collect();
        let found = find(&providers, &settings("https://rules.acme.io")).await;
        let count = asked.iter().filter(|a| a.load(Ordering::Relaxed)).count();
        (found, count)
    }

    fn token(text: &str) -> Outcome {
        Outcome::Found(Credentials {
            token: Token(text.to_owned()),
            source: CredentialSource("a test"),
        })
    }

    fn expired() -> Outcome {
        Outcome::Unusable("the badge has expired".to_owned())
    }

    fn unreachable() -> Outcome {
        Outcome::Unreachable("no answer".to_owned())
    }

    #[tokio::test]
    async fn the_first_credentials_found_win() {
        let (found, asked) = find_among(vec![Outcome::Absent, token("b"), token("c")]).await;
        assert_eq!(found.expect("found").token, Token("b".to_owned()));
        assert_eq!(asked, 2);
    }

    #[tokio::test]
    async fn an_expired_or_unreachable_provider_leaves_the_next_ones_a_chance() {
        let (found, _) = find_among(vec![expired(), unreachable(), token("c")]).await;
        assert_eq!(found.expect("found").token, Token("c".to_owned()));
    }

    #[tokio::test]
    async fn a_refusal_stops_the_search() {
        let refusal = Outcome::Refused(RemoteError::TokenScope {
            url: String::new(),
            scope: String::new(),
        });
        let (found, asked) = find_among(vec![refusal, token("b")]).await;
        assert!(
            matches!(found, Err(Fetch::Failed(RemoteError::TokenScope { .. }))),
            "{found:?}"
        );
        assert_eq!(asked, 1);
    }

    #[tokio::test]
    async fn an_unreachable_provider_lets_the_cache_stand_in() {
        for outcomes in [
            vec![unreachable(), Outcome::Absent],
            vec![expired(), unreachable()],
            vec![unreachable(), expired()],
        ] {
            let (found, _) = find_among(outcomes).await;
            assert!(
                matches!(&found, Err(Fetch::Unreachable(cause)) if cause == "no answer"),
                "{found:?}"
            );
        }
    }

    #[tokio::test]
    async fn without_credentials_the_error_says_whether_a_session_expired() {
        for (outcomes, expected) in [
            (vec![], "none were found"),
            (vec![Outcome::Absent], "none were found"),
            (
                vec![expired(), Outcome::Absent],
                "needs credentials: the badge has expired, and no other credentials were found",
            ),
        ] {
            let (found, _) = find_among(outcomes).await;
            let Err(Fetch::Failed(RemoteError::Unauthenticated { cause, .. })) = found else {
                panic!("{found:?}");
            };
            assert!(cause.contains(expected), "{cause}");
        }
    }

    #[tokio::test]
    async fn the_error_names_every_credential_that_does_not_serve() {
        let refused = Outcome::Unusable("the job is refused".to_owned());
        let (found, _) = find_among(vec![refused, expired()]).await;
        let Err(Fetch::Failed(RemoteError::Unauthenticated { cause, .. })) = found else {
            panic!("{found:?}");
        };
        assert!(
            cause.contains("the job is refused; the badge has expired"),
            "{cause}"
        );
    }

    /// The token also wins over a session store that is wrong: it is not looked at.
    #[tokio::test]
    async fn the_token_variable_comes_before_the_session() {
        let folder = tempfile::tempdir().expect("tempdir");
        let settings = settings("https://rules.acme.io");
        let http = Http::direct();
        let without = home(folder.path(), &[]);
        let with = home(
            folder.path(),
            &[
                ("RULELINK_TOKEN", "from-variable"),
                ("RULELINK_TOKEN_URL", "https://rules.acme.io"),
            ],
        );
        let wrong_store = Environment::of(&[
            ("RULELINK_TOKEN", "from-variable"),
            ("RULELINK_TOKEN_URL", "https://rules.acme.io"),
            ("RULELINK_SESSION_STORE", "cloud"),
        ]);
        let session = Session {
            access_token: "from-session".to_owned(),
            refresh_token: None,
            expires_at: None,
            token_endpoint: "https://id.acme.io/token".to_owned(),
            client_id: "rulelink".to_owned(),
        };
        let store = Store::of(&settings, &without).expect("store");
        store.save(&session).expect("save");

        let discovery = json!({"contract": 1});
        for (environment, expected) in [
            (&with, "from-variable"),
            (&wrong_store, "from-variable"),
            (&without, "from-session"),
        ] {
            let found = find(&providers(&http, environment, &discovery), &settings).await;
            assert_eq!(found.expect("found").token, Token(expected.to_owned()));
        }
    }

    /// Its token is for another Remote, so it is refused: a session asked first would serve.
    #[tokio::test]
    async fn the_identity_of_the_job_comes_before_the_session_and_after_the_token() {
        let folder = tempfile::tempdir().expect("tempdir");
        let settings = settings("https://rules.acme.io");
        let (http, discovery) = (Http::direct(), json!({"contract": 1}));
        let identity = ("RULELINK_ID_TOKEN", "not-for-this-remote");
        let job = home(folder.path(), &[identity]);
        let session = Session {
            access_token: "from-session".to_owned(),
            refresh_token: None,
            expires_at: None,
            token_endpoint: "https://id.acme.io/token".to_owned(),
            client_id: "rulelink".to_owned(),
        };
        let store = Store::of(&settings, &job).expect("store");
        store.save(&session).expect("save");
        let found = find(&providers(&http, &job, &discovery), &settings).await;
        assert!(
            matches!(found, Err(Fetch::Failed(RemoteError::IdentityScope { .. }))),
            "{found:?}"
        );

        let with_token = home(
            folder.path(),
            &[
                identity,
                ("RULELINK_TOKEN", "from-variable"),
                ("RULELINK_TOKEN_URL", "https://rules.acme.io"),
            ],
        );
        let found = find(&providers(&http, &with_token, &discovery), &settings).await;
        assert_eq!(
            found.expect("found").token,
            Token("from-variable".to_owned())
        );
    }
}
