//! The session of `rulelink login`, renewed when it has expired.

use async_trait::async_trait;

use super::{CredentialProvider, CredentialSource, Credentials, Outcome};
use crate::RemoteSettings;
use crate::environment::Environment;
use crate::http::{Http, Token};
use crate::oidc::Renewal;
use crate::session::{Session, Store};

/// The session kept for the Remote and Tenant.
pub(super) struct LoginSession<'a> {
    pub(super) http: &'a Http,
    pub(super) environment: &'a Environment,
}

#[async_trait]
impl CredentialProvider for LoginSession<'_> {
    async fn credentials(&self, settings: &RemoteSettings) -> Outcome {
        let store = match Store::of(settings, self.environment) {
            Ok(store) => store,
            Err(error) => return Outcome::Refused(error),
        };
        let Some(session) = store.load() else {
            return Outcome::Absent;
        };
        if session.is_fresh() {
            return found(session);
        }
        match crate::oidc::refresh(self.http, &session).await {
            Renewal::Renewed(renewed) => {
                // A session that cannot be kept still serves this command.
                let _ = store.save(&renewed);
                found(renewed)
            }
            Renewal::Refused(cause) => Outcome::Unusable(format!(
                "the session of `rulelink login` has expired and cannot be renewed ({cause})"
            )),
            Renewal::Unreachable(cause) => Outcome::Unreachable(cause),
        }
    }
}

fn found(session: Session) -> Outcome {
    Outcome::Found(Credentials {
        token: Token(session.access_token),
        source: CredentialSource("the session of `rulelink login`"),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::super::tests::{home, settings};
    use super::*;
    use crate::RemoteError;

    /// A session whose access token expired in 1970.
    fn expired(token_endpoint: &str) -> Session {
        Session {
            access_token: "old".to_owned(),
            refresh_token: Some("refresh".to_owned()),
            expires_at: Some(0),
            token_endpoint: token_endpoint.to_owned(),
            client_id: "rulelink".to_owned(),
        }
    }

    /// What the provider gives with `session` kept, and the session kept afterwards.
    async fn outcome(session: Option<&Session>) -> (Outcome, Option<Session>) {
        let folder = tempfile::tempdir().expect("tempdir");
        let environment = home(folder.path(), &[]);
        let settings = settings("https://rules.acme.io");
        let store = Store::of(&settings, &environment).expect("store");
        if let Some(session) = session {
            store.save(session).expect("save");
        }
        let http = Http::direct();
        let provider = LoginSession {
            http: &http,
            environment: &environment,
        };
        (provider.credentials(&settings).await, store.load())
    }

    async fn identity_provider(answer: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(answer)
            .mount(&server)
            .await;
        server
    }

    #[tokio::test]
    async fn no_session_is_absent() {
        let (found, _) = outcome(None).await;
        assert!(matches!(found, Outcome::Absent), "{found:?}");
    }

    #[tokio::test]
    async fn a_fresh_session_is_found() {
        let session = Session {
            expires_at: None,
            ..expired("https://id.acme.io/token")
        };
        let (found, _) = outcome(Some(&session)).await;
        let Outcome::Found(credentials) = found else {
            panic!("{found:?}");
        };
        assert_eq!(credentials.token, Token("old".to_owned()));
        assert_eq!(
            credentials.source.to_string(),
            "the session of `rulelink login`"
        );
    }

    #[tokio::test]
    async fn an_expired_session_is_renewed_and_kept() {
        let server = identity_provider(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "new", "expires_in": 3600})),
        )
        .await;
        let (found, kept) = outcome(Some(&expired(&server.uri()))).await;
        let Outcome::Found(credentials) = found else {
            panic!("{found:?}");
        };
        assert_eq!(credentials.token, Token("new".to_owned()));
        assert_eq!(kept.expect("kept").access_token, "new");
    }

    #[tokio::test]
    async fn a_session_the_identity_provider_refuses_is_expired() {
        let server = identity_provider(
            ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_grant"})),
        )
        .await;
        let (found, _) = outcome(Some(&expired(&server.uri()))).await;
        let Outcome::Unusable(cause) = found else {
            panic!("{found:?}");
        };
        assert_eq!(
            cause,
            "the session of `rulelink login` has expired and cannot be renewed (the identity provider refused: invalid_grant)"
        );
    }

    #[tokio::test]
    async fn an_identity_provider_that_fails_is_unreachable() {
        let server = identity_provider(ResponseTemplate::new(500)).await;
        let (found, _) = outcome(Some(&expired(&server.uri()))).await;
        assert!(matches!(found, Outcome::Unreachable(_)), "{found:?}");
    }

    #[tokio::test]
    async fn an_unknown_session_store_is_refused() {
        let http = Http::direct();
        let environment = Environment::of(&[("RULELINK_SESSION_STORE", "cloud")]);
        let found = LoginSession {
            http: &http,
            environment: &environment,
        }
        .credentials(&settings("https://rules.acme.io"))
        .await;
        assert!(
            matches!(found, Outcome::Refused(RemoteError::SessionStore { .. })),
            "{found:?}"
        );
    }
}
