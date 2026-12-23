//! The identity token a CI issues to each job, exchanged for a short-lived token of the
//! Remote (RFC 8693): the CI stores no secret.
//!
//! The repository chooses `remote.url`, so an identity token must be useless to a Remote it
//! is not for: its audience is always the Remote it is sent to.

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::{Method, Url};
use serde_json::Value;

use super::{CredentialProvider, CredentialSource, Credentials, Outcome};
use crate::environment::Environment;
use crate::http::{Failure, Http, Token, bounded, oauth_error};
use crate::settings::secure_url;
use crate::{RemoteError, RemoteSettings};

/// The variable where a CI puts the identity token of the job.
const ID_TOKEN_VARIABLE: &str = "RULELINK_ID_TOKEN";
/// Where a job of GitHub Actions asks for an identity token, if it has `id-token: write`.
const GITHUB_URL_VARIABLE: &str = "ACTIONS_ID_TOKEN_REQUEST_URL";
/// What the job shows there.
const GITHUB_TOKEN_VARIABLE: &str = "ACTIONS_ID_TOKEN_REQUEST_TOKEN";

const EXCHANGE_GRANT: &str = "urn:ietf:params:oauth:grant-type:token-exchange";
const ID_TOKEN_TYPE: &str = "urn:ietf:params:oauth:token-type:id_token";

/// The identity of the CI job the command runs in.
pub(super) struct JobIdentity<'a> {
    pub(super) http: &'a Http,
    pub(super) environment: &'a Environment,
    /// `oidc.token_exchange` of the discovery document; null if it has none.
    pub(super) endpoint: &'a Value,
}

/// Where the identity token of the job comes from.
enum IdentityOrigin<'a> {
    /// The CI put it in [`ID_TOKEN_VARIABLE`], for an audience its configuration names.
    Variable(&'a str),
    /// GitHub Actions gives it at `url`, for the audience asked for.
    GitHub { url: &'a str, token: &'a str },
}

#[async_trait]
impl CredentialProvider for JobIdentity<'_> {
    async fn credentials(&self, settings: &RemoteSettings) -> Outcome {
        self.exchanged(settings).await.map_or_else(
            |none| none,
            |token| {
                Outcome::Found(Credentials {
                    token,
                    source: CredentialSource("the identity of this CI job"),
                })
            },
        )
    }
}

impl JobIdentity<'_> {
    /// The token of the Remote for this job, or the outcome that says why there is none.
    async fn exchanged(&self, settings: &RemoteSettings) -> Result<Token, Outcome> {
        let origin = self.origin().ok_or(Outcome::Absent)?;
        // First: a token for another Remote is a mistake whatever this one offers.
        if let IdentityOrigin::Variable(token) = origin {
            check_audience(token, settings).map_err(Outcome::Refused)?;
        }
        let endpoint = own_endpoint(self.endpoint, settings).map_err(Outcome::Unusable)?;
        let identity = match origin {
            IdentityOrigin::Variable(token) => Token(token.to_owned()),
            IdentityOrigin::GitHub { url, token } => self.ask_github(url, token, settings).await?,
        };
        self.exchange(&endpoint, &identity, settings).await
    }

    fn origin(&self) -> Option<IdentityOrigin<'_>> {
        if let Some(token) = self.environment.filled(ID_TOKEN_VARIABLE) {
            return Some(IdentityOrigin::Variable(token));
        }
        Some(IdentityOrigin::GitHub {
            url: self.environment.filled(GITHUB_URL_VARIABLE)?,
            token: self.environment.filled(GITHUB_TOKEN_VARIABLE)?,
        })
    }

    /// An identity token of GitHub Actions whose audience is the Remote.
    async fn ask_github(
        &self,
        url: &str,
        token: &str,
        settings: &RemoteSettings,
    ) -> Result<Token, Outcome> {
        let mut url = secure_url(url).map_err(|why| {
            Outcome::Unusable(format!("{GITHUB_URL_VARIABLE} cannot be used ({why})"))
        })?;
        url.query_pairs_mut()
            .append_pair("audience", settings.url.as_str());
        let answer = self
            .http
            .json(Method::GET, url, Some(&Token(token.to_owned())), None)
            .await
            .map_err(|failure| {
                no_token(&failure, "GitHub Actions gives this job no identity token")
            })?;
        Token::from_json(&answer["value"]).ok_or_else(|| {
            Outcome::Unusable("GitHub Actions answers without an identity token".to_owned())
        })
    }

    /// Exchanges `identity` at `endpoint` for a token of the Remote.
    async fn exchange(
        &self,
        endpoint: &Url,
        Token(identity): &Token,
        settings: &RemoteSettings,
    ) -> Result<Token, Outcome> {
        let resource = settings.project_url(&[]);
        let form = [
            ("grant_type", EXCHANGE_GRANT),
            ("subject_token", identity),
            ("subject_token_type", ID_TOKEN_TYPE),
            ("resource", resource.as_str()),
        ];
        let refused = "the Remote does not exchange the identity of this CI job";
        let answer = self
            .http
            .form(endpoint.as_str(), &form)
            .await
            .map_err(|failure| no_token(&failure, refused))?;
        let bearer = answer["token_type"]
            .as_str()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("Bearer"));
        Token::from_json(&answer["access_token"])
            .filter(|_| bearer)
            .ok_or_else(|| {
                let cause = oauth_error(&answer)
                    .unwrap_or_else(|| "no Bearer token in its answer".to_owned());
                Outcome::Unusable(format!("{refused} ({cause})"))
            })
    }
}

/// The outcome of a request for a token that failed: `what`, and why.
fn no_token(failure: &Failure, what: &str) -> Outcome {
    let cause = format!("{what} ({failure})");
    if failure.is_down() {
        Outcome::Unreachable(cause)
    } else {
        Outcome::Unusable(cause)
    }
}

/// The exchange `endpoint` of the discovery document, if it is on the Remote itself: the
/// document cannot send the identity of the job elsewhere. Otherwise why not, as a clause.
fn own_endpoint(endpoint: &Value, settings: &RemoteSettings) -> Result<Url, String> {
    let raw = match endpoint {
        Value::Null => {
            return Err("the Remote does not accept the identity of a CI job".to_owned());
        }
        Value::String(raw) => raw,
        _ => return Err("the token exchange of the Remote is not a text".to_owned()),
    };
    let refused = |why: &str| {
        let shown = bounded(raw);
        format!("the token exchange `{shown}` of the Remote cannot be used ({why})")
    };
    let url = secure_url(raw).map_err(|why| refused(&why))?;
    if settings.url.has_origin_of(&url) {
        Ok(url)
    } else {
        Err(refused("it is on another host"))
    }
}

/// Checks that the only audience of the identity token `token` is the Remote: any other one
/// could use the token there, and this Remote could use a token meant for another. The
/// signature is for the Remote to check.
fn check_audience(token: &str, settings: &RemoteSettings) -> Result<(), RemoteError> {
    let refused = |scope: String| RemoteError::IdentityScope {
        url: settings.url.to_string(),
        scope,
    };
    // Never echo the token.
    let claims = claims(token).ok_or_else(|| refused("is not a JSON Web Token".to_owned()))?;
    let audiences = match &claims["aud"] {
        Value::Array(several) => several.as_slice(),
        one => std::slice::from_ref(one),
    };
    match audiences {
        [Value::String(only)] if only == settings.url.as_str() => Ok(()),
        [Value::String(only)] => Err(refused(format!("is for the audience `{}`", bounded(only)))),
        [] | [_] => Err(refused("names no audience".to_owned())),
        _ => Err(refused("is for several audiences".to_owned())),
    }
}

/// The claims of a signed JWT, unchecked.
fn claims(token: &str) -> Option<Value> {
    let mut parts = token.split('.');
    let (Some(_), Some(claims), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::{body_string_contains, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::super::tests::settings;
    use super::*;

    fn jwt(claims: &Value) -> String {
        format!("e30.{}.c2ln", URL_SAFE_NO_PAD.encode(claims.to_string()))
    }

    /// What the provider gives to a job with `variables`, when the Remote at `url` names
    /// `endpoint`.
    async fn outcome(url: &str, endpoint: Value, variables: &[(&str, &str)]) -> Outcome {
        JobIdentity {
            http: &Http::direct(),
            environment: &Environment::of(variables),
            endpoint: &endpoint,
        }
        .credentials(&settings(url))
        .await
    }

    /// A server that answers `answer` to an exchange, and gives the identity token `id` to a
    /// GitHub job that asks for its own URL as audience.
    async fn server(answer: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/exchange"))
            .and(body_string_contains("subject_token="))
            .respond_with(answer)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/id"))
            .and(query_param("api-version", "2.0"))
            .and(query_param("audience", server.uri()))
            .and(header("authorization", "Bearer request"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"value": "id"})))
            .mount(&server)
            .await;
        for (at, answer) in [
            ("/down", ResponseTemplate::new(503)),
            (
                "/empty",
                ResponseTemplate::new(200).set_body_json(json!({})),
            ),
        ] {
            Mock::given(path(at))
                .respond_with(answer)
                .mount(&server)
                .await;
        }
        server
    }

    /// What a job with `RULELINK_ID_TOKEN` gets when the exchange answers `answer`.
    async fn exchanged(answer: ResponseTemplate) -> Outcome {
        let server = server(answer).await;
        let url = server.uri();
        let token = jwt(&json!({"aud": url}));
        let endpoint = json!(format!("{url}/exchange"));
        outcome(&url, endpoint, &[(ID_TOKEN_VARIABLE, &token)]).await
    }

    /// What a GitHub job gets when it asks for its identity token at `path`.
    async fn on_github(path: &str) -> (Outcome, usize) {
        let granted = json!({"access_token": "granted", "token_type": "bearer"});
        let server = server(ResponseTemplate::new(200).set_body_json(granted)).await;
        let url = server.uri();
        let ask = format!("{url}{path}");
        let variables = [
            (GITHUB_URL_VARIABLE, ask.as_str()),
            (GITHUB_TOKEN_VARIABLE, "request"),
        ];
        let found = outcome(&url, json!(format!("{url}/exchange")), &variables).await;
        let received = server.received_requests().await.unwrap_or_default();
        (found, received.len())
    }

    #[tokio::test]
    async fn the_token_of_the_variable_is_exchanged() {
        let granted = json!({"access_token": " granted ", "token_type": "Bearer"});
        let found = exchanged(ResponseTemplate::new(200).set_body_json(granted)).await;
        let Outcome::Found(credentials) = found else {
            panic!("{found:?}");
        };
        assert_eq!(credentials.token, Token("granted".to_owned()));
    }

    #[tokio::test]
    async fn github_is_asked_for_a_token_for_the_remote() {
        let (found, requests) = on_github("/id?api-version=2.0").await;
        assert!(matches!(found, Outcome::Found(_)), "{found:?}");
        assert_eq!(requests, 2);
    }

    #[tokio::test]
    async fn without_a_token_of_github_nothing_is_exchanged() {
        for (at, down) in [("/elsewhere", false), ("/empty", false), ("/down", true)] {
            let (found, requests) = on_github(at).await;
            let (Outcome::Unusable(cause) | Outcome::Unreachable(cause)) = &found else {
                panic!("{at}: {found:?}");
            };
            assert!(cause.contains("GitHub Actions"), "{at}: {cause}");
            assert_eq!(matches!(found, Outcome::Unreachable(_)), down, "{at}");
            assert_eq!(requests, 1, "{at}");
        }
    }

    #[tokio::test]
    async fn the_request_token_of_github_is_not_sent_in_clear() {
        let variables = [
            (GITHUB_URL_VARIABLE, "http://github.example/id"),
            (GITHUB_TOKEN_VARIABLE, "request"),
        ];
        let endpoint = json!("https://rules.acme.io/exchange");
        let found = outcome("https://rules.acme.io", endpoint, &variables).await;
        assert!(
            matches!(&found, Outcome::Unusable(cause) if cause.contains(GITHUB_URL_VARIABLE)),
            "{found:?}"
        );
    }

    #[tokio::test]
    async fn without_an_identity_there_are_no_credentials() {
        for variables in [
            &[][..],
            &[(ID_TOKEN_VARIABLE, " ")],
            &[(GITHUB_URL_VARIABLE, "https://github.example/id")],
            &[(GITHUB_TOKEN_VARIABLE, "request")],
        ] {
            let endpoint = json!("https://rules.acme.io/exchange");
            let found = outcome("https://rules.acme.io", endpoint, variables).await;
            assert!(matches!(found, Outcome::Absent), "{found:?}");
        }
    }

    #[tokio::test]
    async fn a_remote_without_an_exchange_is_named_as_the_cause() {
        let token = jwt(&json!({"aud": "https://rules.acme.io"}));
        for variables in [
            &[(ID_TOKEN_VARIABLE, token.as_str())][..],
            &[
                (GITHUB_URL_VARIABLE, "https://github.example/id"),
                (GITHUB_TOKEN_VARIABLE, "request"),
            ],
        ] {
            let found = outcome("https://rules.acme.io", Value::Null, variables).await;
            assert!(
                matches!(&found, Outcome::Unusable(cause) if cause.contains("does not accept")),
                "{found:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_token_for_another_remote_is_refused_whatever_this_one_offers() {
        let token = jwt(&json!({"aud": "https://other.example"}));
        for endpoint in [Value::Null, json!("https://evil.example/token")] {
            let variables = [(ID_TOKEN_VARIABLE, token.as_str())];
            let found = outcome("https://rules.acme.io", endpoint, &variables).await;
            assert!(
                matches!(found, Outcome::Refused(RemoteError::IdentityScope { .. })),
                "{found:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_refused_exchange_gives_the_reason_of_the_remote() {
        let refusal = json!({"error": "invalid_request", "error_description": "not this branch"});
        for (answer, reason) in [
            (
                ResponseTemplate::new(400).set_body_json(refusal),
                "invalid_request (not this branch)",
            ),
            (ResponseTemplate::new(403), "HTTP 403"),
            (
                ResponseTemplate::new(400)
                    .set_body_json(json!({"error": {"code": "forbidden", "message": "no way"}})),
                "(no way)",
            ),
            (
                ResponseTemplate::new(200)
                    .set_body_json(json!({"access_token": " ", "token_type": "Bearer"})),
                "no Bearer token",
            ),
            (
                ResponseTemplate::new(200)
                    .set_body_json(json!({"access_token": "t", "token_type": "DPoP"})),
                "no Bearer token",
            ),
        ] {
            let found = exchanged(answer).await;
            assert!(
                matches!(&found, Outcome::Unusable(cause) if cause.contains(reason)),
                "{found:?}"
            );
        }
    }

    #[tokio::test]
    async fn an_exchange_that_fails_is_unreachable() {
        for answer in [
            ResponseTemplate::new(500),
            ResponseTemplate::new(503),
            ResponseTemplate::new(429),
            ResponseTemplate::new(200).set_body_string("<html>"),
        ] {
            let found = exchanged(answer).await;
            assert!(matches!(found, Outcome::Unreachable(_)), "{found:?}");
        }
    }

    #[test]
    fn an_exchange_must_be_on_the_remote_itself() {
        let remote = settings("https://rules.acme.io/team");
        let own = json!("https://Rules.acme.io:443/oauth/token");
        assert!(own_endpoint(&own, &remote).is_ok());
        for refused in [
            "https://evil.example/oauth/token",
            "https://rules.acme.io.evil.example/token",
            "https://rules.acme.io:8443/token",
            "https://rules.acme.io@evil.example/token",
            "http://rules.acme.io/token",
            "/oauth/token",
            "",
        ] {
            assert!(own_endpoint(&json!(refused), &remote).is_err(), "{refused}");
        }
        assert!(own_endpoint(&json!(42), &remote).is_err());
        // It ends up in the log of the CI, where a line may be a command.
        let hostile = json!("x\n::error::pwned");
        let cause = own_endpoint(&hostile, &remote).expect_err("refused");
        assert!(!cause.contains('\n'), "{cause}");
    }

    #[test]
    fn an_identity_token_is_used_only_when_its_one_audience_is_the_remote() {
        let remote = settings("https://rules.acme.io");
        for audience in [
            json!("https://rules.acme.io"),
            json!(["https://rules.acme.io"]),
        ] {
            let token = jwt(&json!({"aud": audience}));
            assert!(check_audience(&token, &remote).is_ok(), "{audience}");
        }
        for (audience, said) in [
            (json!("https://evil.example"), "`https://evil.example`"),
            (
                json!("https://rules.acme.io/other"),
                "`https://rules.acme.io/other`",
            ),
            (json!("rules.acme.io"), "`rules.acme.io`"),
            // The Remote compares it as it is written.
            (json!("https://rules.acme.io/"), "`https://rules.acme.io/`"),
            (json!("a\nb"), "`a b`"),
            (
                json!(["https://rules.acme.io", "https://evil.example"]),
                "several audiences",
            ),
            (json!([]), "no audience"),
            (json!(null), "no audience"),
            (json!(1), "no audience"),
        ] {
            let error = check_audience(&jwt(&json!({"aud": audience})), &remote);
            let error = error.expect_err("refused").to_string();
            assert!(error.contains(said), "{audience}: {error}");
        }
    }

    #[test]
    fn a_value_that_is_not_an_identity_token_is_refused_and_not_shown() {
        let remote = settings("https://rules.acme.io");
        for secret in ["s3cr3t", "a.s3cr3t", "a.s3cr3t.c", "a.s3cr3t.c.d"] {
            let error = check_audience(secret, &remote).expect_err("refused");
            assert!(!error.to_string().contains("s3cr3t"), "{error}");
            assert!(
                error.to_string().contains("not a JSON Web Token"),
                "{error}"
            );
        }
    }
}
