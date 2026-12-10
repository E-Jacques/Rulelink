//! What the Jira Recipes share: their settings (`url`, `edition`, `pattern`), the
//! connection checked by `prepare`, and the Rules found in issues.

use std::sync::OnceLock;

use external_services::jira_api::{self, EditionChoice, Issue, JiraClient, JiraConfig, JiraError};
use rulelink_adapter_sdk::{
    ConfigError, Preparation, Problem, RawValue, RecipeError, required_text,
};
use rulelink_import::{Candidate, Refused, RegexExtractor};
use rulelink_model::Origin;

/// The variable holding the e-mail address of the account (Cloud).
pub(crate) const EMAIL_VARIABLE: &str = "RULELINK_JIRA_EMAIL";
/// The variable holding the API token (Cloud) or personal access token (Data Center).
pub(crate) const TOKEN_VARIABLE: &str = "RULELINK_JIRA_TOKEN";

/// `origin.kind` of a Rule found in a Jira issue.
const ORIGIN_KIND: &str = "jira";

/// Declares the settings of a Jira Recipe, under `[recipe.<id>]`: `Url`, `Edition`,
/// `Pattern`, each a [`Property`](rulelink_adapter_sdk::Property) named after the section.
macro_rules! jira_settings {
    ($section:literal) => {
        /// `url`: the Jira site.
        #[derive(Debug)]
        pub(crate) struct Url(pub(crate) String);

        impl rulelink_adapter_sdk::Property for Url {
            const KEY: &'static str = concat!($section, ".url");

            fn parse(
                raw: Option<&rulelink_adapter_sdk::RawValue>,
            ) -> rulelink_adapter_sdk::ConfigResult<Self> {
                $crate::jira::url(Self::KEY, raw)
                    .map(|url| rulelink_adapter_sdk::WithWarnings::new(Self(url)))
            }
        }

        /// `edition`: `auto`, `cloud` or `data-center`.
        #[derive(Debug)]
        pub(crate) struct Edition(pub(crate) external_services::jira_api::EditionChoice);

        impl rulelink_adapter_sdk::Property for Edition {
            const KEY: &'static str = concat!($section, ".edition");

            fn parse(
                raw: Option<&rulelink_adapter_sdk::RawValue>,
            ) -> rulelink_adapter_sdk::ConfigResult<Self> {
                $crate::jira::edition(Self::KEY, raw)
                    .map(|edition| rulelink_adapter_sdk::WithWarnings::new(Self(edition)))
            }
        }

        /// `pattern`: how Rules are written in an issue.
        #[derive(Debug)]
        pub(crate) struct Pattern(pub(crate) rulelink_import::RegexExtractor);

        impl rulelink_adapter_sdk::Property for Pattern {
            const KEY: &'static str = concat!($section, ".pattern");

            fn parse(
                raw: Option<&rulelink_adapter_sdk::RawValue>,
            ) -> rulelink_adapter_sdk::ConfigResult<Self> {
                $crate::jira::pattern(Self::KEY, raw)
                    .map(|pattern| rulelink_adapter_sdk::WithWarnings::new(Self(pattern)))
            }
        }

        /// Reads `[recipe.<id>]`: every problem, or the connection and the extractor.
        fn settings(
            table: rulelink_adapter_sdk::RawTable,
        ) -> rulelink_adapter_sdk::ConfigResult<$crate::jira::Settings> {
            let parsed = rulelink_adapter_sdk::TableParser::new(table)
                .property::<Url>()
                .property::<Edition>()
                .property::<Pattern>()
                .finish()?;
            let read = |error: rulelink_adapter_sdk::UndeclaredProperty| {
                rulelink_adapter_sdk::ConfigError::new(rulelink_adapter_sdk::Problem::new(
                    error.key,
                    error.to_string(),
                ))
            };
            let map = &parsed.value;
            let settings = $crate::jira::Settings::new(
                &map.get::<Url>().map_err(read)?.0,
                map.get::<Edition>().map_err(read)?.0,
                map.get::<Pattern>().map_err(read)?.0.clone(),
            );
            Ok(rulelink_adapter_sdk::WithWarnings {
                value: settings,
                warnings: parsed.warnings,
            })
        }
    };
}

pub(crate) use jira_settings;

/// The accepted settings of a Jira Recipe, and the client once `prepare` connected.
#[derive(Debug)]
pub(crate) struct Settings {
    config: JiraConfig,
    extractor: RegexExtractor,
    client: OnceLock<JiraClient>,
}

impl Settings {
    pub(crate) fn new(url: &str, edition: EditionChoice, extractor: RegexExtractor) -> Self {
        let mut config = JiraConfig::new(url, EMAIL_VARIABLE, TOKEN_VARIABLE);
        config.edition = edition;
        Self {
            config,
            extractor,
            client: OnceLock::new(),
        }
    }

    /// Connects, checking the credentials. Missing or refused ones are reported to the
    /// person, naming the variable; any other failure stops the run.
    pub(crate) async fn prepare(&self) -> Result<Preparation, RecipeError> {
        if self.client.get().is_some() {
            return Ok(Preparation::Ready);
        }
        match JiraClient::connect(self.config.clone()).await {
            Ok(client) => {
                // Only `prepare` sets it, and only once.
                let _ = self.client.set(client);
                Ok(Preparation::Ready)
            }
            Err(
                err @ (JiraError::MissingCredentials { .. } | JiraError::CredentialsRefused { .. }),
            ) => Ok(Preparation::NeedsAuthentication(err.to_string())),
            Err(err) => Err(service(&err)),
        }
    }

    /// The client `prepare` connected.
    pub(crate) fn client(&self) -> Result<&JiraClient, RecipeError> {
        self.client
            .get()
            .ok_or_else(|| RecipeError::Internal("the Jira Recipe was not prepared".to_owned()))
    }

    /// The Rules written in each issue, in order, and the issues whose origin is refused.
    pub(crate) fn candidates(&self, issues: &[Issue]) -> (Vec<Candidate>, Vec<Refused>) {
        let mut found = Vec::new();
        let mut refused = Vec::new();
        for issue in issues {
            match Origin::new(ORIGIN_KIND, Some(&issue.key), Some(&issue.url)) {
                Ok(origin) => {
                    found.extend(
                        self.extractor
                            .extract(&issue.key, &issue.description, &origin),
                    );
                }
                Err(reason) => refused.push(Refused {
                    label: issue.key.clone(),
                    title: issue.summary.clone(),
                    reason,
                }),
            }
        }
        (found, refused)
    }
}

/// A failure of Jira that is not the person's input: the run stops (exit 4).
pub(crate) fn service(err: &JiraError) -> RecipeError {
    RecipeError::Service(err.to_string())
}

/// Jira refused the request itself (`400`), such as a JQL query it cannot read: the
/// person's input, with Jira's messages.
pub(crate) fn refused_request(err: &JiraError) -> Option<String> {
    match err {
        JiraError::Rejected {
            status: 400,
            messages,
            ..
        } if !messages.is_empty() => Some(format!("Jira refused it: {}", messages.join("; "))),
        JiraError::Rejected { status: 400, .. } => Some("Jira refused it".to_owned()),
        _ => None,
    }
}

pub(crate) fn url(key: &'static str, raw: Option<&RawValue>) -> Result<String, ConfigError> {
    let url = required_text(key, raw)?;
    jira_api::check_url(url)
        .map(|()| url.to_owned())
        .map_err(|err| refuse(key, &err.to_string()))
}

pub(crate) fn edition(
    key: &'static str,
    raw: Option<&RawValue>,
) -> Result<EditionChoice, ConfigError> {
    let Some(raw) = raw else {
        return Ok(EditionChoice::Auto);
    };
    match required_text(key, Some(raw))? {
        "auto" => Ok(EditionChoice::Auto),
        "cloud" => Ok(EditionChoice::Cloud),
        "data-center" => Ok(EditionChoice::DataCenter),
        other => Err(refuse(
            key,
            &format!(
                "unknown edition \"{}\", expected one of: \"auto\", \"cloud\", \"data-center\"",
                other.escape_debug()
            ),
        )),
    }
}

pub(crate) fn pattern(
    key: &'static str,
    raw: Option<&RawValue>,
) -> Result<RegexExtractor, ConfigError> {
    let pattern = match raw {
        None => RegexExtractor::DEFAULT_PATTERN,
        Some(raw) => required_text(key, Some(raw))?,
    };
    RegexExtractor::new(pattern)
        .map_err(|err| refuse(key, &format!("the pattern is refused: {err}")))
}

fn refuse(key: &'static str, why: &str) -> ConfigError {
    ConfigError::new(Problem::new(key, format!("`{key}`: {why}")))
}
