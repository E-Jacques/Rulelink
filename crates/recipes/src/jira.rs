//! What the Jira Recipes share: their common settings (`url`, `edition`, `pattern`), the
//! connection checked by `prepare`, and the Rules found in issues.

use std::sync::OnceLock;

use rulelink_adapter_sdk::{
    ConfigError, Preparation, Problem, RawValue, RecipeContext, RecipeError, Step, required_text,
};
use rulelink_external_services::jira_api::{
    self, EditionChoice, Issue, JiraClient, JiraConfig, JiraError,
};
use rulelink_import::{Candidate, Proposals, Refused, RegexExtractor};
use rulelink_model::Origin;

/// The variable holding the e-mail address of the account (Cloud).
pub(crate) const EMAIL_VARIABLE: &str = "RULELINK_JIRA_EMAIL";
/// The variable holding the API token (Cloud) or personal access token (Data Center).
pub(crate) const TOKEN_VARIABLE: &str = "RULELINK_JIRA_TOKEN";

/// `origin.kind` of a Rule found in a Jira issue.
const ORIGIN_KIND: &str = "jira";

/// Declares the common settings of a Jira Recipe under `[recipe.<id>]` — `Url`, `Edition`,
/// `Pattern`, each a [`Property`](rulelink_adapter_sdk::Property) — and `fn settings`, which
/// reads them together with the Recipe's own properties listed after the section. A
/// property's key is a constant, hence one declaration per Recipe.
///
/// `settings(table)` gives the [`JiraSource`] and the parsed map, from which the Recipe
/// reads its own properties.
macro_rules! jira_settings {
    ($section:literal $(, $own:ty)* $(,)?) => {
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
        pub(crate) struct Edition(pub(crate) rulelink_external_services::jira_api::EditionChoice);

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

        /// Reads `[recipe.<id>]`: every problem, or the Jira source and the parsed map.
        fn settings(
            table: rulelink_adapter_sdk::RawTable,
        ) -> rulelink_adapter_sdk::ConfigResult<(
            $crate::jira::JiraSource,
            rulelink_adapter_sdk::ConfigMap,
        )> {
            let parsed = rulelink_adapter_sdk::TableParser::new(table)
                .property::<Url>()
                .property::<Edition>()
                .property::<Pattern>()
                $(.property::<$own>())*
                .finish()?;
            let map = &parsed.value;
            let source = $crate::jira::JiraSource::new(
                &$crate::jira::read::<Url>(map)?.0,
                $crate::jira::read::<Edition>(map)?.0,
                $crate::jira::read::<Pattern>(map)?.0.clone(),
            );
            Ok(rulelink_adapter_sdk::WithWarnings {
                value: (source, parsed.value),
                warnings: parsed.warnings,
            })
        }
    };
}

pub(crate) use jira_settings;

/// A property the parser declared, read back from `map`.
pub(crate) fn read<P: rulelink_adapter_sdk::Property>(
    map: &rulelink_adapter_sdk::ConfigMap,
) -> Result<&P, ConfigError> {
    map.get::<P>()
        .map_err(|error| ConfigError::new(Problem::new(error.key, error.to_string())))
}

/// A Jira site to read issues from, with how Rules are written in them.
///
/// The client is connected by [`JiraSource::prepare`] and kept for the Steps: the Recipe
/// contract gives `prepare` and `next` only `&self`, so it lives in a [`OnceLock`].
#[derive(Debug)]
pub(crate) struct JiraSource {
    config: JiraConfig,
    extractor: RegexExtractor,
    client: OnceLock<JiraClient>,
}

impl JiraSource {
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
                // Only `prepare` sets it; a second call returned above.
                let _ = self.client.set(client);
                Ok(Preparation::Ready)
            }
            Err(
                err @ (JiraError::MissingCredentials { .. } | JiraError::CredentialsRefused { .. }),
            ) => Ok(Preparation::NeedsAuthentication(err.to_string())),
            Err(err) => Err(service(&err)),
        }
    }

    /// The client `prepare` connected. The core always prepares a Recipe before its Steps,
    /// so a missing one is a bug.
    pub(crate) fn client(&self) -> Result<&JiraClient, RecipeError> {
        self.client
            .get()
            .ok_or_else(|| RecipeError::Internal("the Jira Recipe was not prepared".to_owned()))
    }

    /// Imports the Rules written in `issues` into the Source of `context`: the Step every
    /// Jira Recipe ends with.
    pub(crate) async fn import(
        &self,
        context: &RecipeContext,
        issues: &[Issue],
    ) -> Result<Step, RecipeError> {
        let (candidates, mut refused) = self.candidates(issues);
        let (proposals, invalid) = Proposals::from_candidates(candidates);
        refused.extend(invalid);
        let outcomes = crate::import::import(context, proposals).await?;
        Ok(Step::Done(crate::import::summary(outcomes, refused)))
    }

    /// The Rules written in each issue, in order. Those of an issue whose key or address
    /// cannot be an origin are refused one by one; an issue holding no Rule gives nothing.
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
                Err(reason) => {
                    // Extracted with a bare origin only to name the Rules refused.
                    let Ok(bare) = Origin::new(ORIGIN_KIND, None, None) else {
                        continue;
                    };
                    let rules = self
                        .extractor
                        .extract(&issue.key, &issue.description, &bare);
                    refused.extend(rules.into_iter().map(|rule| Refused {
                        label: rule.label,
                        title: rule.title,
                        reason: reason.clone(),
                    }));
                }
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

/// A refusal of `key`, naming it.
pub(crate) fn refuse(key: &'static str, why: &str) -> ConfigError {
    ConfigError::new(Problem::new(key, format!("`{key}`: {why}")))
}
