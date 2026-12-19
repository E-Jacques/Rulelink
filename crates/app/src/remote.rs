//! Signing in to the Remote of a project, and out of it.

use std::path::Path;
use std::time::Duration;

use rulelink_adapter_remote::Flow;
use rulelink_adapter_sdk::{CancellationToken, WithWarnings};

use crate::Error;
use crate::workspace::remote_settings;

/// How often a sign-in looks whether the person stopped it.
const CANCEL_POLL: Duration = Duration::from_millis(200);

/// The Remote and Tenant a session is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOf {
    /// `remote.url`.
    pub url: String,
    /// `remote.tenant`.
    pub tenant: String,
}

/// Signs in to the Remote of the project in `root`, and keeps the session. `show` is given
/// each line the person must read: the URL to open, or the code to enter.
///
/// # Errors
/// [`Error::Config`] without a valid `[remote]`; [`Error::Remote`] when the Remote or the
/// identity provider cannot be reached, offers no OpenID Connect, or refuses the sign-in;
/// [`Error::Internal`] when the session cannot be kept; [`Error::Interrupted`] when the
/// person stops the command first.
pub async fn login(
    root: &Path,
    cancel: &CancellationToken,
    flow: Flow,
    show: &mut (dyn FnMut(&str) + Send),
) -> Result<WithWarnings<SessionOf>, Error> {
    let settings = remote_settings(root, cancel)?;
    let signed_in = rulelink_adapter_remote::login(&settings.value, flow, show);
    let stopped = async {
        while !cancel.is_cancelled() {
            tokio::time::sleep(CANCEL_POLL).await;
        }
    };
    tokio::select! {
        result = signed_in => result?,
        () = stopped => {
            return Err(Error::Interrupted("the sign-in was stopped; no session was kept".to_owned()));
        }
    }
    Ok(session_of(settings))
}

/// Forgets the session of the Remote and Tenant of the project in `root`. Contacts nothing.
/// Returns whether there was one.
///
/// # Errors
/// [`Error::Config`] without a valid `[remote]`, or for an unknown
/// `RULELINK_SESSION_STORE`; [`Error::Internal`] when the session cannot be removed.
pub fn logout(
    root: &Path,
    cancel: &CancellationToken,
) -> Result<WithWarnings<(SessionOf, bool)>, Error> {
    let settings = remote_settings(root, cancel)?;
    let had = rulelink_adapter_remote::logout(&settings.value)?;
    let WithWarnings { value, warnings } = session_of(settings);
    Ok(WithWarnings {
        value: (value, had),
        warnings,
    })
}

fn session_of(
    settings: WithWarnings<rulelink_adapter_remote::RemoteSettings>,
) -> WithWarnings<SessionOf> {
    WithWarnings {
        value: SessionOf {
            url: settings.value.url.to_string(),
            tenant: settings.value.tenant.to_string(),
        },
        warnings: settings.warnings,
    }
}
