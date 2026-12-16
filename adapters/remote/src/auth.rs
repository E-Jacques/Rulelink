//! Which credentials a command uses: `RULELINK_TOKEN`, else the session of `rulelink login`,
//! else a token asked over SSH. The first one found wins.

use std::time::Duration;

use serde_json::Value;

use crate::http::{Http, Token};
use crate::session::Store;
use crate::{RemoteError, RemoteSettings};

/// The variable holding a technical token.
pub(crate) const TOKEN_VARIABLE: &str = "RULELINK_TOKEN";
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

/// The credentials of this command, if any is found.
pub(crate) async fn find(
    http: &Http,
    settings: &RemoteSettings,
    ssh_address: Option<&str>,
) -> Result<Option<Credentials>, RemoteError> {
    if let Some(token) = std::env::var(TOKEN_VARIABLE)
        .ok()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
    {
        return Ok(Some(Credentials {
            token: Token(token),
            source: CredentialSource::Variable,
        }));
    }
    let store = Store::of(settings)?;
    if let Some(session) = store.load() {
        let fresh = if session.is_fresh() {
            Some(session)
        } else {
            let refreshed = crate::oidc::refresh(http, &session).await;
            if let Some(refreshed) = &refreshed {
                // A session that cannot be kept still serves this command.
                let _ = store.save(refreshed);
            }
            refreshed
        };
        if let Some(session) = fresh {
            return Ok(Some(Credentials {
                token: Token(session.access_token),
                source: CredentialSource::Session,
            }));
        }
    }
    Ok(ssh(ssh_address, settings).await.map(|token| Credentials {
        token,
        source: CredentialSource::Ssh,
    }))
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
