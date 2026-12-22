//! `RULELINK_TOKEN`, used only with `RULELINK_TOKEN_URL` naming the Remote: a repository's
//! `rulelink.toml` alone cannot draw it to another host.

use async_trait::async_trait;

use super::{CredentialProvider, CredentialSource, Credentials, Outcome};
use crate::environment::Environment;
use crate::http::Token;
use crate::{RemoteError, RemoteSettings, RemoteUrl};

/// The variable holding a technical token.
const TOKEN_VARIABLE: &str = "RULELINK_TOKEN";
/// The variable naming the Remote the technical token is for.
const TOKEN_URL_VARIABLE: &str = "RULELINK_TOKEN_URL";

/// The technical token of the environment. One given for another Remote is refused, rather
/// than passed over for other credentials.
pub(super) struct TokenVariable<'a> {
    pub(super) environment: &'a Environment,
}

#[async_trait]
impl CredentialProvider for TokenVariable<'_> {
    async fn credentials(&self, settings: &RemoteSettings) -> Outcome {
        let Some(token) = self.environment.filled(TOKEN_VARIABLE) else {
            return Outcome::Absent;
        };
        match check_scope(settings, self.environment.filled(TOKEN_URL_VARIABLE)) {
            Ok(()) => Outcome::Found(Credentials {
                token: Token(token.to_owned()),
                source: CredentialSource("the token in RULELINK_TOKEN"),
            }),
            Err(error) => Outcome::Refused(error),
        }
    }
}

/// Checks that `scope`, the value of `RULELINK_TOKEN_URL`, names the Remote of `settings`.
fn check_scope(settings: &RemoteSettings, scope: Option<&str>) -> Result<(), RemoteError> {
    let refused = |scope: String| RemoteError::TokenScope {
        url: settings.url.to_string(),
        scope,
    };
    let Some(scope) = scope else {
        return Err(refused("is not set".to_owned()));
    };
    // Never echo a value that is not a URL: it may be the token, set in the wrong variable.
    match RemoteUrl::parse(scope) {
        Ok(named) if named.as_str() == settings.url.as_str() => Ok(()),
        Ok(named) => Err(refused(format!("names `{named}`"))),
        Err(_) => Err(refused("is not a valid URL".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::settings;
    use super::*;

    async fn outcome(variables: &[(&str, &str)]) -> Outcome {
        let environment = Environment::of(variables);
        TokenVariable {
            environment: &environment,
        }
        .credentials(&settings("https://rules.acme.io"))
        .await
    }

    #[tokio::test]
    async fn a_token_for_the_remote_is_found_trimmed() {
        let found = outcome(&[
            (TOKEN_VARIABLE, " t0ken\n"),
            (TOKEN_URL_VARIABLE, " https://rules.acme.io "),
        ])
        .await;
        let Outcome::Found(credentials) = found else {
            panic!("{found:?}");
        };
        assert_eq!(credentials.token, Token("t0ken".to_owned()));
        assert_eq!(
            credentials.source.to_string(),
            "the token in RULELINK_TOKEN"
        );
    }

    #[tokio::test]
    async fn a_missing_or_blank_token_is_absent() {
        for variables in [
            &[][..],
            &[(TOKEN_VARIABLE, "  ")],
            &[(TOKEN_URL_VARIABLE, "https://evil.example")],
        ] {
            let found = outcome(variables).await;
            assert!(matches!(found, Outcome::Absent), "{found:?}");
        }
    }

    #[tokio::test]
    async fn a_token_for_another_remote_is_refused() {
        for variables in [
            &[(TOKEN_VARIABLE, "t")][..],
            &[
                (TOKEN_VARIABLE, "t"),
                (TOKEN_URL_VARIABLE, "https://evil.example"),
            ],
        ] {
            let found = outcome(variables).await;
            assert!(
                matches!(found, Outcome::Refused(RemoteError::TokenScope { .. })),
                "{found:?}"
            );
        }
    }

    #[test]
    fn the_token_is_used_only_with_the_url_of_its_remote() {
        let remote = settings("https://rules.acme.io");
        assert!(check_scope(&remote, Some("https://rules.acme.io")).is_ok());
        assert!(check_scope(&remote, Some("https://Rules.Acme.io/")).is_ok());
        for refused in [
            None,
            Some("https://evil.example"),
            Some("https://rules.acme.io.evil.example"),
            Some("http://rules.acme.io"),
            Some("https://rules.acme.io:8443"),
            Some("https://rules.acme.io/other"),
            Some("not a url"),
        ] {
            let error = check_scope(&remote, refused).expect_err("refused");
            assert!(
                matches!(error, RemoteError::TokenScope { .. }),
                "{refused:?}: {error}"
            );
        }
        let secret = "s3cr3t-token-value";
        let error = check_scope(&remote, Some(secret)).expect_err("refused");
        assert!(!error.to_string().contains(secret), "{error}");
        assert!(error.to_string().contains("is not a valid URL"), "{error}");
    }
}
