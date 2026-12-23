//! `[remote]`: which Remote, Tenant and project the repository uses.

use rulelink_adapter_sdk::{
    AdapterConfig, ConfigError, ConfigMap, ConfigResult, Problem, Property, RawTable, RawValue,
    TableParser, UndeclaredProperty, WithWarnings, required_text,
};

/// The hosts on which a Remote may be reached over plain `http`: the machine itself.
const LOOPBACK: &[&str] = &["localhost", "127.0.0.1", "[::1]"];

/// Longest Tenant or project name.
const MAX_NAME_CHARS: usize = 64;

/// The address of a Remote: `https`, or `http` on the machine itself; a host; no user, query
/// or fragment. Kept without a trailing `/`.
///
/// ```
/// use rulelink_adapter_remote::RemoteUrl;
///
/// assert_eq!(RemoteUrl::parse("https://rules.acme.io/").unwrap().as_str(), "https://rules.acme.io");
/// assert!(RemoteUrl::parse("http://rules.acme.io").is_err());
/// assert!(RemoteUrl::parse("http://127.0.0.1:8080").is_ok());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteUrl(reqwest::Url);

impl RemoteUrl {
    /// Checks `raw`.
    ///
    /// # Errors
    /// Why `raw` cannot be the address of a Remote, as a sentence.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let url = secure_url(raw)?;
        if url.query().is_some() || url.fragment().is_some() {
            return Err("it must not have a query (`?`) or a fragment (`#`)".to_owned());
        }
        Ok(Self(url))
    }

    /// The host of the Remote, lower case.
    pub(crate) fn host(&self) -> String {
        self.0.host_str().unwrap_or_default().to_ascii_lowercase()
    }

    /// The URL, without its trailing `/`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str().trim_end_matches('/')
    }

    /// Whether `url` has the scheme, host and port of the Remote.
    pub(crate) fn has_origin_of(&self, url: &reqwest::Url) -> bool {
        self.0.origin() == url.origin()
    }

    /// The URL with `segments` added to its path, each escaped.
    pub(crate) fn join(&self, segments: &[&str]) -> reqwest::Url {
        let mut url = self.0.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().extend(segments);
        }
        url
    }

    /// A name for files kept for this Remote: its host, port and path, with every other
    /// character than letters, digits, `.` and `-` turned into `_`, then the start of a hash
    /// of the URL, so two Remotes never share a session (`h:8443` and `h/8443`).
    pub(crate) fn file_key(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut key = self.0.host_str().unwrap_or_default().to_owned();
        if let Some(port) = self.0.port() {
            key.push('_');
            key.push_str(&port.to_string());
        }
        key.push_str(self.0.path().trim_end_matches('/'));
        let readable: String = key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let digest = Sha256::digest(self.as_str().as_bytes());
        let [a, b, c, d, ..] = digest.as_slice() else {
            return readable;
        };
        format!("{readable}-{a:02x}{b:02x}{c:02x}{d:02x}")
    }
}

impl std::fmt::Display for RemoteUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A Tenant or project name: letters, digits, `-`, `_` and `.`, 1 to 64 characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(String);

impl Name {
    /// Checks `raw`.
    ///
    /// # Errors
    /// Why it is refused.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let name = raw.trim();
        let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err(format!("it must have 1 to {MAX_NAME_CHARS} characters"));
        }
        if !name.chars().all(allowed) || name == "." || name == ".." {
            return Err("use letters, digits, `-`, `_` and `.` only".to_owned());
        }
        Ok(Self(name.to_owned()))
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn refused(key: &str, why: &str) -> ConfigError {
    ConfigError::new(Problem::new(key, format!("`{key}`: {why}")))
}

/// `remote.url`. Required.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlSetting(pub RemoteUrl);

impl Property for UrlSetting {
    const KEY: &'static str = "remote.url";

    fn parse(raw: Option<&RawValue>) -> ConfigResult<Self> {
        let text = required_text(Self::KEY, raw)?;
        let url = RemoteUrl::parse(text).map_err(|why| refused(Self::KEY, &why))?;
        Ok(WithWarnings::new(Self(url)))
    }
}

/// `remote.tenant`. Required.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenantSetting(pub Name);

impl Property for TenantSetting {
    const KEY: &'static str = "remote.tenant";

    fn parse(raw: Option<&RawValue>) -> ConfigResult<Self> {
        let text = required_text(Self::KEY, raw)?;
        let name = Name::parse(text).map_err(|why| refused(Self::KEY, &why))?;
        Ok(WithWarnings::new(Self(name)))
    }
}

/// `remote.project`. Required.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSetting(pub Name);

impl Property for ProjectSetting {
    const KEY: &'static str = "remote.project";

    fn parse(raw: Option<&RawValue>) -> ConfigResult<Self> {
        let text = required_text(Self::KEY, raw)?;
        let name = Name::parse(text).map_err(|why| refused(Self::KEY, &why))?;
        Ok(WithWarnings::new(Self(name)))
    }
}

/// Parses `[remote]`.
#[derive(Debug, Clone, Copy)]
pub struct RemoteConfig;

impl AdapterConfig for RemoteConfig {
    fn kind(&self) -> &'static str {
        "remote"
    }

    fn parse(&self, table: RawTable) -> ConfigResult<ConfigMap> {
        TableParser::new(table)
            .property::<UrlSetting>()
            .property::<TenantSetting>()
            .property::<ProjectSetting>()
            .finish()
    }
}

/// Checks that `raw` is a URL Rulelink may send a token to: HTTPS (HTTP only on this
/// machine), with a host and no user or password in it.
///
/// # Errors
/// Why `raw` cannot be used, as a sentence.
pub(crate) fn secure_url(raw: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(raw.trim()).map_err(|e| format!("not a URL ({e})"))?;
    let host = url.host_str().unwrap_or_default();
    if host.is_empty() {
        return Err("it has no host".to_owned());
    }
    match url.scheme() {
        "https" => {}
        "http" if LOOPBACK.contains(&host) => {}
        "http" => {
            return Err(
                "it must start with https://; http:// is accepted only for localhost".to_owned(),
            );
        }
        other => return Err(format!("`{other}` is not https")),
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("it must not hold a user or a password".to_owned());
    }
    Ok(url)
}

/// The Remote, Tenant and project `[remote]` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSettings {
    /// `remote.url`.
    pub url: RemoteUrl,
    /// `remote.tenant`.
    pub tenant: Name,
    /// `remote.project`.
    pub project: Name,
}

impl RemoteSettings {
    /// The settings that [`RemoteConfig`] parsed into `settings`.
    ///
    /// # Errors
    /// [`UndeclaredProperty`] if `[remote]` was not parsed into `settings`.
    pub fn from_config(settings: &ConfigMap) -> Result<Self, UndeclaredProperty> {
        Ok(Self {
            url: settings.get::<UrlSetting>()?.0.clone(),
            tenant: settings.get::<TenantSetting>()?.0.clone(),
            project: settings.get::<ProjectSetting>()?.0.clone(),
        })
    }

    /// The URL of the project in the contract, with `route` added to its path.
    pub(crate) fn project_url(&self, route: &[&str]) -> reqwest::Url {
        let project = [
            "v1",
            "tenants",
            self.tenant.as_str(),
            "projects",
            self.project.as_str(),
        ];
        self.url.join(&[&project, route].concat())
    }

    /// `acme/payments`.
    #[must_use]
    pub fn project_path(&self) -> String {
        format!("{}/{}", self.tenant, self.project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_url_keeps_its_path_and_loses_its_trailing_slash() {
        let url = RemoteUrl::parse(" https://acme.io/rules/ ").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(url.as_str(), "https://acme.io/rules");
        assert_eq!(
            url.join(&["v1", "tenants", "a b"]).as_str(),
            "https://acme.io/rules/v1/tenants/a%20b"
        );
        assert!(
            url.file_key().starts_with("acme.io_rules-"),
            "{}",
            url.file_key()
        );
        let key = |raw| {
            RemoteUrl::parse(raw)
                .unwrap_or_else(|e| panic!("{e}"))
                .file_key()
        };
        assert_ne!(key("https://h.io:8443"), key("https://h.io/8443"));
    }

    #[test]
    fn unsafe_urls_are_refused() {
        for raw in [
            "ftp://acme.io",
            "http://acme.io",
            "https://u:p@acme.io",
            "https://acme.io?x=1",
            "https://acme.io#a",
            "acme.io",
        ] {
            assert!(RemoteUrl::parse(raw).is_err(), "{raw}");
        }
        assert!(RemoteUrl::parse("http://localhost:9").is_ok());
    }

    #[test]
    fn names_are_bounded_and_safe_in_a_path() {
        assert!(Name::parse("acme-1.eu_x").is_ok());
        for raw in ["", "a b", "a/b", "..", &"a".repeat(65)] {
            assert!(Name::parse(raw).is_err(), "{raw}");
        }
    }
}
