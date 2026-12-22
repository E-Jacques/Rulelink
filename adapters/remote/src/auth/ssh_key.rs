//! A short-lived token the Remote gives over SSH, for the key the person already uses.

use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;

use super::{CredentialProvider, CredentialSource, Credentials, Outcome};
use crate::RemoteSettings;
use crate::http::Token;

/// Longest wait for `ssh` to answer.
const SSH_WAIT: Duration = Duration::from_secs(20);

/// The person's SSH key. Any failure means no credentials: SSH is only tried.
pub(super) struct SshKey<'a> {
    /// The address the discovery document gives, if it gives one.
    pub(super) address: Option<&'a str>,
}

#[async_trait]
impl CredentialProvider for SshKey<'_> {
    async fn credentials(&self, settings: &RemoteSettings) -> Outcome {
        ssh(self.address, settings)
            .await
            .map_or(Outcome::Absent, |token| {
                Outcome::Found(Credentials {
                    token,
                    source: CredentialSource("a token asked over SSH"),
                })
            })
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

/// Asks the Remote for a token over SSH, with the user's own key and configuration.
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
    token_in(&output.stdout)
}

/// The token in the Remote's `answer`, if it holds one that is not blank.
fn token_in(answer: &[u8]) -> Option<Token> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let token = answer["token"].as_str()?.trim();
    (!token.is_empty()).then(|| Token(token.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::super::tests::settings;
    use super::*;

    #[tokio::test]
    async fn without_an_address_on_the_host_of_the_remote_there_are_no_credentials() {
        for address in [None, Some("git@evil.example")] {
            let found = SshKey { address }
                .credentials(&settings("https://rules.acme.io"))
                .await;
            assert!(matches!(found, Outcome::Absent), "{found:?}");
        }
    }

    #[test]
    fn only_an_answer_with_a_token_gives_one() {
        assert_eq!(
            token_in(br#"{"token": " t0ken "}"#),
            Some(Token("t0ken".to_owned()))
        );
        for refused in ["", "Welcome!", "{}", r#"{"token": " "}"#, r#"{"token": 1}"#] {
            assert_eq!(token_in(refused.as_bytes()), None, "{refused}");
        }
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
