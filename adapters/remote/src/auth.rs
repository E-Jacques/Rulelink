//! Which credentials a command uses: `RULELINK_TOKEN`, else the session of `rulelink login`,
//! else a token asked over SSH. The first one found wins. `RULELINK_TOKEN` is used only with
//! `RULELINK_TOKEN_URL` naming the Remote: a repository's `rulelink.toml` alone cannot draw
//! it to another host.

use std::time::Duration;

use serde_json::Value;

use crate::http::{Http, Token};
use crate::oidc::Renewal;
use crate::session::{Session, Store};
use crate::{Operation, RemoteError, RemoteSettings, RemoteUrl};

/// The variable holding a technical token.
pub(crate) const TOKEN_VARIABLE: &str = "RULELINK_TOKEN";
/// The variable naming the Remote the technical token is for.
pub(crate) const TOKEN_URL_VARIABLE: &str = "RULELINK_TOKEN_URL";
/// Longest wait for `ssh` to answer.
const SSH_WAIT: Duration = Duration::from_secs(20);

/// Where the credentials of a command come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialSource {
    /// `RULELINK_TOKEN`.
    Variable,
    /// The session of `rulelink login`.
    Session,
    /// A token the Remote gave over SSH.
    Ssh,
}

impl std::fmt::Display for CredentialSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Variable => "the token in RULELINK_TOKEN",
            Self::Session => "the session of `rulelink login`",
            Self::Ssh => "a token asked over SSH",
        })
    }
}

/// A token and where it comes from.
#[derive(Debug, Clone)]
pub(crate) struct Credentials {
    pub(crate) token: Token,
    pub(crate) source: CredentialSource,
}

/// The credentials of this command.
///
/// # Errors
/// [`RemoteError::TokenScope`] when `RULELINK_TOKEN` is set for another Remote;
/// [`RemoteError::Unreachable`] when only an expired session could serve and the identity
/// provider gives no answer, so the cache can stand in; [`RemoteError::Unauthenticated`]
/// when nothing serves.
pub(crate) async fn find(
    http: &Http,
    settings: &RemoteSettings,
    ssh_address: Option<&str>,
) -> Result<Credentials, RemoteError> {
    if let Some(token) = variable(TOKEN_VARIABLE) {
        check_scope(settings, variable(TOKEN_URL_VARIABLE).as_deref())?;
        return Ok(Credentials {
            token: Token(token),
            source: CredentialSource::Variable,
        });
    }
    let expired = match session(http, settings).await? {
        Ok(credentials) => return Ok(credentials),
        Err(expired) => expired,
    };
    if let Some(token) = ssh(ssh_address, settings).await {
        return Ok(Credentials {
            token,
            source: CredentialSource::Ssh,
        });
    }
    Err(none_found(settings, expired))
}

/// Whether the person gave credentials for this Remote: a token that names it, or a session.
pub(crate) fn is_chosen(settings: &RemoteSettings) -> bool {
    let token = variable(TOKEN_VARIABLE).is_some()
        && check_scope(settings, variable(TOKEN_URL_VARIABLE).as_deref()).is_ok();
    token || Store::of(settings).is_ok_and(|store| store.load().is_some())
}

/// The credentials of the session of `rulelink login`, renewed if it has expired; else why
/// an expired one could not be, if there is one.
async fn session(
    http: &Http,
    settings: &RemoteSettings,
) -> Result<Result<Credentials, Option<Expired>>, RemoteError> {
    let store = Store::of(settings)?;
    let Some(session) = store.load() else {
        return Ok(Err(None));
    };
    let credentials = |session: Session| Credentials {
        token: Token(session.access_token),
        source: CredentialSource::Session,
    };
    if session.is_fresh() {
        return Ok(Ok(credentials(session)));
    }
    Ok(match crate::oidc::refresh(http, &session).await {
        Renewal::Renewed(renewed) => {
            // A session that cannot be kept still serves this command.
            let _ = store.save(&renewed);
            Ok(credentials(renewed))
        }
        Renewal::Refused(cause) => Err(Some(Expired::Refused(cause))),
        Renewal::Unreachable(cause) => Err(Some(Expired::Unreachable(cause))),
    })
}

/// The error when no credentials serve. An identity provider that cannot be reached is
/// like a Remote that cannot be: the cache can stand in.
fn none_found(settings: &RemoteSettings, expired: Option<Expired>) -> RemoteError {
    let url = settings.url.to_string();
    match expired {
        Some(Expired::Unreachable(cause)) => RemoteError::Unreachable {
            url,
            operation: Operation::RenewSession,
            cause,
        },
        Some(Expired::Refused(cause)) => RemoteError::Unauthenticated {
            url,
            cause: format!(
                "needs credentials: the session of `rulelink login` has expired and cannot be renewed ({cause}), and no other credentials were found"
            ),
        },
        None => RemoteError::Unauthenticated {
            url,
            cause: "needs credentials and none were found".to_owned(),
        },
    }
}

/// Why an expired session could not be renewed.
enum Expired {
    Refused(String),
    Unreachable(String),
}

/// The trimmed value of `name`, if set and not blank.
fn variable(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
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

/// `address` if it is `[user@]host` with the host of the Remote: the Remote cannot make
/// `ssh` connect elsewhere with the user's keys, nor pass it an option or a character a
/// `ProxyCommand` would read.
fn ssh_address<'a>(address: &'a str, remote_host: &str) -> Option<&'a str> {
    let (user, host) = address.rsplit_once('@').unwrap_or(("", address));
    let plain = |part: &str| {
        part.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };
    let valid = plain(user)
        && plain(host)
        && !user.starts_with('-')
        && host.eq_ignore_ascii_case(remote_host);
    valid.then_some(address)
}

/// Asks the Remote for a token over SSH, with the user's own key and configuration. Any
/// failure means no token: SSH is only tried.
async fn ssh(address: Option<&str>, settings: &RemoteSettings) -> Option<Token> {
    let address = ssh_address(address?, &settings.url.host())?;
    let mut command = tokio::process::Command::new("ssh");
    command
        .args([
            "-o",
            "BatchMode=yes",
            "--",
            address,
            "rulelink-authenticate",
        ])
        .arg(settings.project_path())
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(SSH_WAIT, command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let answer: Value = serde_json::from_slice(&output.stdout).ok()?;
    let token = answer["token"].as_str()?.trim();
    (!token.is_empty()).then(|| Token(token.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(url: &str) -> RemoteSettings {
        RemoteSettings {
            url: RemoteUrl::parse(url).expect("url"),
            tenant: crate::Name::parse("acme").expect("tenant"),
            project: crate::Name::parse("payments").expect("project"),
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

    #[test]
    fn an_ssh_address_must_be_plain_and_on_the_host_of_the_remote() {
        let host = "rules.acme.io";
        assert_eq!(
            ssh_address("git@rules.acme.io", host),
            Some("git@rules.acme.io")
        );
        assert_eq!(ssh_address("Rules.Acme.io", host), Some("Rules.Acme.io"));
        for refused in [
            "git@evil.io",
            "-oProxyCommand=x@rules.acme.io",
            "git@rules.acme.io;id",
            "g it@rules.acme.io",
            "git@rules.acme.io:22",
            "a@b@rules.acme.io",
            "",
        ] {
            assert_eq!(ssh_address(refused, host), None, "{refused}");
        }
    }
}
