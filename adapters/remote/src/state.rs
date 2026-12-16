//! The state of a project as the Remote sends it, and the cache that keeps the last one.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rulelink_check::{Code, Level, Levels};
use rulelink_model::RuleSet;
use serde_json::{Value, json};

use crate::{RemoteError, RemoteSettings};

/// The Rules and levels of a project, as the Remote holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// The Rules and their numbering record.
    pub rules: RuleSet,
    /// The levels of the Findings.
    pub levels: Levels,
    /// The Finding names this version does not know, ignored.
    pub unknown_findings: Vec<String>,
}

/// Reads the answer to `GET …/state`. Unknown keys are ignored; a missing field, Rules of
/// the wrong shape, an unknown or impossible level stop here.
pub(crate) fn parse(url: &str, state: &Value) -> Result<Snapshot, RemoteError> {
    let unsupported = |detail: String| RemoteError::Unsupported {
        url: url.to_owned(),
        detail,
    };
    let rules = state
        .get("rules")
        .ok_or_else(|| unsupported("a state without `rules`".to_owned()))?;
    let levels = state
        .get("levels")
        .ok_or_else(|| unsupported("a state without `levels`".to_owned()))?;
    let rules = rulelink_adapter_json::parse_rules(Path::new(url), &rules.to_string())
        .map_err(|e| unsupported(format!("Rules this version cannot read ({e})")))?;
    let Value::Object(levels) = levels else {
        return Err(unsupported("`levels` that is not an object".to_owned()));
    };
    let mut parsed = Levels::default();
    let mut unknown_findings = Vec::new();
    for (name, value) in levels {
        let Ok(code) = name.parse::<Code>() else {
            unknown_findings.push(name.clone());
            continue;
        };
        let level = value
            .as_str()
            .and_then(|text| text.parse::<Level>().ok())
            .ok_or_else(|| unsupported(format!("the level {value} for the Finding `{name}`")))?;
        parsed.set(code, level).map_err(|e| {
            unsupported(format!("the level {value} for the Finding `{name}` ({e})"))
        })?;
    }
    Ok(Snapshot {
        rules,
        levels: parsed,
        unknown_findings,
    })
}

/// The file that keeps the last state read from one project of one Remote, in the user's
/// cache folder.
#[derive(Debug, Clone)]
pub(crate) struct Cache(Option<PathBuf>);

/// A state read from the cache.
pub(crate) struct Cached {
    pub(crate) snapshot: Snapshot,
    /// When it was read from the Remote, RFC 3339.
    pub(crate) read_at: String,
}

impl Cache {
    pub(crate) fn of(settings: &RemoteSettings) -> Self {
        Self(crate::folders::cache().map(|root| {
            root.join("rulelink")
                .join("remote")
                .join(settings.url.file_key())
                .join(settings.tenant.as_str())
                .join(format!("{}.json", settings.project))
        }))
    }

    /// Keeps `state`, read now. A failure only means the next offline command has less.
    pub(crate) fn keep(&self, state: &Value) {
        if let Some(path) = &self.0 {
            let read_at = humantime::format_rfc3339_seconds(SystemTime::now()).to_string();
            let content = json!({"read_at": read_at, "state": state}).to_string();
            let _ = crate::folders::replace_private(path, &content);
        }
    }

    /// The last state kept, if there is one that can still be read.
    pub(crate) fn read(&self, url: &str) -> Option<Result<Cached, RemoteError>> {
        let text = std::fs::read_to_string(self.0.as_ref()?).ok()?;
        let kept: Value = serde_json::from_str(&text).ok()?;
        let read_at = kept["read_at"].as_str()?.to_owned();
        Some(parse(url, &kept["state"]).map(|snapshot| Cached { snapshot, read_at }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(levels: &Value) -> Value {
        json!({"rules": {"format": 1, "rules": []}, "levels": levels, "extra": 1})
    }

    #[test]
    fn known_levels_are_set_and_unknown_findings_listed() {
        let snapshot = parse("u", &state(&json!({"orphan-rule": "error", "next": "off"})))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(snapshot.unknown_findings, ["next"]);
        assert_ne!(snapshot.levels, Levels::default());
    }

    #[test]
    fn an_unknown_or_fixed_level_and_a_missing_field_are_unsupported() {
        for levels in [
            json!({"orphan-rule": "fatal"}),
            json!({"orphan-rule": 1}),
            json!({"duplicate-id": "off"}),
            json!([]),
        ] {
            assert!(
                matches!(
                    parse("u", &state(&levels)),
                    Err(RemoteError::Unsupported { .. })
                ),
                "{levels}"
            );
        }
        let no_levels = json!({"rules": {"format": 1}});
        assert!(matches!(
            parse("u", &no_levels),
            Err(RemoteError::Unsupported { .. })
        ));
    }
}
