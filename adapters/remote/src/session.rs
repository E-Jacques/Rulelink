//! The session of `rulelink login`, kept per Remote and Tenant in the OS keychain or, without
//! one, in a file only the user can read.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::environment::Environment;
use crate::{RemoteError, RemoteSettings};

/// The variable that chooses where sessions are kept.
const STORE_VARIABLE: &str = "RULELINK_SESSION_STORE";
/// The keychain service every session is kept under.
const SERVICE: &str = "rulelink";

/// What `rulelink login` got from the identity provider.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Session {
    pub(crate) access_token: String,
    #[serde(default)]
    pub(crate) refresh_token: Option<String>,
    /// Seconds since 1970 after which the access token is no longer valid.
    #[serde(default)]
    pub(crate) expires_at: Option<u64>,
    /// Where to refresh it.
    pub(crate) token_endpoint: String,
    pub(crate) client_id: String,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session(..)")
    }
}

/// Seconds since 1970.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Session {
    /// Whether the access token is still valid for a minute.
    pub(crate) fn is_fresh(&self) -> bool {
        self.expires_at.is_none_or(|at| now() + 60 < at)
    }
}

/// Where sessions are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// The keychain if it works, else the file.
    Auto,
    /// The file; a session an earlier build kept in the keychain is still read and removed.
    FileFirst,
    Keychain,
    File,
}

impl Choice {
    /// Whether keychain failures are tolerated, because the file can serve.
    fn keychain_optional(self) -> bool {
        matches!(self, Self::Auto | Self::FileFirst)
    }
}

/// Where sessions are kept when `RULELINK_SESSION_STORE` does not say. On Linux, the keyring
/// the `keyring` crate reaches is the kernel's, which forgets a session at reboot: the file
/// keeps it. A session already in the keyring is still read, and `logout` still removes it.
const DEFAULT_CHOICE: Choice = if cfg!(target_os = "linux") {
    Choice::FileFirst
} else {
    Choice::Auto
};

fn choice(environment: &Environment) -> Result<Choice, RemoteError> {
    match environment.text(STORE_VARIABLE) {
        None => Ok(DEFAULT_CHOICE),
        Some(value) => match value.trim() {
            "" => Ok(DEFAULT_CHOICE),
            "keychain" => Ok(Choice::Keychain),
            "file" => Ok(Choice::File),
            _ => Err(RemoteError::SessionStore {
                variable: STORE_VARIABLE,
                value: value.to_owned(),
            }),
        },
    }
}

/// The sessions of one Remote and Tenant.
pub(crate) struct Store {
    url: String,
    account: String,
    file: Option<PathBuf>,
    choice: Choice,
}

impl Store {
    pub(crate) fn of(
        settings: &RemoteSettings,
        environment: &Environment,
    ) -> Result<Self, RemoteError> {
        Ok(Self {
            url: settings.url.to_string(),
            account: format!("{} {}", settings.url, settings.tenant),
            file: crate::folders::config(environment).map(|root| {
                root.join("rulelink")
                    .join("sessions")
                    .join(settings.url.file_key())
                    .join(format!("{}.json", settings.tenant))
            }),
            choice: choice(environment)?,
        })
    }

    fn failed(&self, action: &'static str, cause: impl std::fmt::Display) -> RemoteError {
        RemoteError::Session {
            url: self.url.clone(),
            action,
            cause: cause.to_string(),
        }
    }

    fn entry(&self) -> keyring::Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, &self.account)
    }

    /// The session kept, if any. A session that cannot be read is no session.
    pub(crate) fn load(&self) -> Option<Session> {
        let from_keychain = || {
            let text = self.entry().ok()?.get_password().ok()?;
            serde_json::from_str(&text).ok()
        };
        let from_file = || {
            let text = std::fs::read_to_string(self.file.as_ref()?).ok()?;
            serde_json::from_str(&text).ok()
        };
        let session: Session = match self.choice {
            Choice::Keychain => from_keychain(),
            Choice::File => from_file(),
            Choice::Auto => from_keychain().or_else(from_file),
            Choice::FileFirst => from_file().or_else(from_keychain),
        }?;
        // The refresh token is sent to this endpoint: a file edited by hand must not redirect it.
        crate::settings::secure_url(&session.token_endpoint).ok()?;
        Some(session)
    }

    /// Keeps `session`, replacing the one kept.
    pub(crate) fn save(&self, session: &Session) -> Result<(), RemoteError> {
        let text = serde_json::to_string(session).map_err(|e| self.failed("kept", e))?;
        let in_keychain = || {
            self.entry()
                .and_then(|entry| entry.set_password(&text))
                .map_err(|e| self.failed("kept in the keychain", e))
        };
        match self.choice {
            Choice::Keychain => in_keychain(),
            Choice::File | Choice::FileFirst => self.save_file(&text),
            Choice::Auto => in_keychain().or_else(|_| self.save_file(&text)),
        }
    }

    fn save_file(&self, text: &str) -> Result<(), RemoteError> {
        let path = self
            .file
            .as_ref()
            .ok_or_else(|| self.failed("kept", "no user configuration folder is known"))?;
        crate::folders::replace_private(path, text)
            .map_err(|e| self.failed("kept", format!("{}: {e}", path.display())))
    }

    /// Forgets the session, wherever it is kept. Returns whether there was one.
    pub(crate) fn delete(&self) -> Result<bool, RemoteError> {
        let mut found = false;
        if self.choice != Choice::File {
            match self.entry().and_then(|entry| entry.delete_credential()) {
                Ok(()) => found = true,
                Err(
                    keyring::Error::NoEntry
                    | keyring::Error::NoStorageAccess(_)
                    | keyring::Error::PlatformFailure(_),
                ) if self.choice.keychain_optional() => {}
                Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(self.failed("removed from the keychain", e)),
            }
        }
        if self.choice != Choice::Keychain {
            if let Some(path) = &self.file {
                match std::fs::remove_file(path) {
                    Ok(()) => found = true,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => {
                        return Err(self.failed("removed", format!("{}: {e}", path.display())));
                    }
                }
            }
        }
        Ok(found)
    }
}
