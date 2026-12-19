//! A project whose `rulelink.toml` has been accepted. Every use case that needs the
//! configuration takes one, so it cannot run before the configuration is checked.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rulelink_adapter_json::JsonAdapter;
use rulelink_adapter_remote::{Notice, Remote, RemoteConfig, RemoteSettings};
use rulelink_adapter_scan_fs::{ScanExclude, ScanFsConfig};
use rulelink_adapter_sdk::{
    AdapterContext, CancellationToken, ConfigMap, ConfigResult, Destination, Property, RawTable,
    RecipeContext, SourceStorage, WithWarnings,
};
use rulelink_check::Levels;
use rulelink_config::{AdapterCatalog, CheckLevels, IdPrefix, RulesPrefix, SourceEntry, Storage};
use rulelink_model::RuleSet;

use crate::{ConfigError, Error};

/// `A::create`, for the list of Source adapters. The compiler checks that every adapter
/// listed reads and writes.
fn create_source<A: SourceStorage + 'static>(
    settings: RawTable,
    context: &AdapterContext,
) -> ConfigResult<Box<dyn SourceStorage>> {
    let parsed = A::create(settings, context)?;
    Ok(WithWarnings {
        value: Box::new(parsed.value),
        warnings: parsed.warnings,
    })
}

/// The adapters built into this version.
const CATALOG: AdapterCatalog<'static> = AdapterCatalog {
    sources: &[SourceEntry {
        kind: JsonAdapter::KIND,
        create: create_source::<JsonAdapter>,
    }],
    scanner: &ScanFsConfig,
    remote: &RemoteConfig,
    // Set when opening: the Recipes are listed by the `recipe` module.
    recipes: &[],
};

/// Reads and checks all of `rulelink.toml` in `root`, contacting nothing.
fn load(
    root: &Path,
    cancel: &CancellationToken,
) -> Result<(AdapterContext, WithWarnings<rulelink_config::Loaded>), Error> {
    let context = AdapterContext {
        project_root: root.to_path_buf(),
        cancel: cancel.clone(),
    };
    let recipes = crate::recipe::identifiers();
    let catalog = AdapterCatalog {
        recipes: &recipes,
        ..CATALOG
    };
    let parsed = rulelink_config::load(&context, catalog)?;
    Ok((context, parsed))
}

/// The `[remote]` settings of the project in `root`, with what its configuration warns
/// about. Contacts nothing.
///
/// # Errors
/// [`Error::Config`] for a missing, unreadable or invalid `rulelink.toml`, or one with no
/// `[remote]` section.
pub(crate) fn remote_settings(
    root: &Path,
    cancel: &CancellationToken,
) -> Result<WithWarnings<RemoteSettings>, Error> {
    let (_, parsed) = load(root, cancel)?;
    match parsed.value.storage {
        Storage::Remote => Ok(WithWarnings {
            value: RemoteSettings::from_config(&parsed.value.configuration)?,
            warnings: parsed.warnings,
        }),
        Storage::Local { .. } => Err(ConfigError::NoRemote.into()),
    }
}

/// An open project: its root, its parsed settings and where its Rules are.
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    cancel: CancellationToken,
    settings: ConfigMap,
    rules: Rules,
    recipes: BTreeMap<&'static str, RawTable>,
    notices: Vec<Notice>,
}

/// Where the Rules and levels of a project are.
#[derive(Debug)]
pub(crate) enum Rules {
    /// The Source in the project; `[check.levels]` in `rulelink.toml`.
    Local {
        source: Arc<dyn SourceStorage>,
        source_path: Option<PathBuf>,
    },
    /// On a Remote: the state read when the project was opened.
    Remote {
        remote: Arc<Remote>,
        rules: RuleSet,
        levels: Levels,
        /// What output names the state by, where it would name the rules file.
        label: PathBuf,
    },
}

impl Workspace {
    /// Reads and checks all of `rulelink.toml` in `root`, and returns the project with what
    /// to warn about before using it. With `[remote]`, reads the state of the Remote, or the
    /// cache when it cannot be reached.
    ///
    /// # Errors
    /// [`Error::Config`] for a missing, unreadable or invalid `rulelink.toml`;
    /// [`Error::Remote`] when the Remote's state can be read neither from it nor from the
    /// cache.
    pub async fn open(
        root: &Path,
        cancel: &CancellationToken,
    ) -> Result<WithWarnings<Self>, Error> {
        let (context, parsed) = load(root, cancel)?;
        let loaded = parsed.value;
        let mut notices = Vec::new();
        let rules = match loaded.storage {
            Storage::Local {
                source,
                source_path,
            } => Rules::Local {
                source: Arc::from(source),
                source_path: source_path.map(|path| path.as_path().to_path_buf()),
            },
            Storage::Remote => {
                let settings = RemoteSettings::from_config(&loaded.configuration)?;
                let label = PathBuf::from(format!("{} {}", settings.url, settings.project_path()));
                let connected = rulelink_adapter_remote::connect(settings).await?;
                notices = connected.notices;
                Rules::Remote {
                    remote: Arc::new(connected.remote),
                    rules: connected.snapshot.rules,
                    levels: connected.snapshot.levels,
                    label,
                }
            }
        };
        Ok(WithWarnings {
            value: Self {
                root: context.project_root,
                cancel: context.cancel,
                settings: loaded.configuration,
                rules,
                recipes: loaded.recipes,
                notices,
            },
            warnings: parsed.warnings,
        })
    }

    /// What the command should tell about the Remote: the cache it used, the Findings it does
    /// not know, the credentials (only worth showing when asked for). Empty without a Remote.
    #[must_use]
    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    /// Whether the Rules are on a Remote.
    #[must_use]
    pub fn is_remote(&self) -> bool {
        matches!(self.rules, Rules::Remote { .. })
    }

    pub(crate) fn rules(&self) -> &Rules {
        &self.rules
    }

    /// The Source in the project, for what only a rules file can do.
    pub(crate) fn local_source(&self) -> Result<&dyn SourceStorage, Error> {
        match &self.rules {
            Rules::Local { source, .. } => Ok(source.as_ref()),
            Rules::Remote { .. } => Err(ConfigError::NoRulesFile.into()),
        }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn id_prefix(&self) -> Result<&IdPrefix, Error> {
        Ok(self.setting::<RulesPrefix>()?.prefix())
    }

    pub(crate) fn cancel(&self) -> &CancellationToken {
        &self.cancel
    }

    /// What a Recipe is given: the project root, the cancellation signal, and where the Rules
    /// it finds go.
    pub(crate) fn recipe_context(&self) -> Result<RecipeContext, Error> {
        let destination = match &self.rules {
            Rules::Local { source, .. } => Destination::Source {
                storage: Arc::clone(source),
                id_prefix: self.id_prefix()?.clone(),
            },
            Rules::Remote { remote, .. } => Destination::Receiver(Arc::clone(remote) as _),
        };
        Ok(RecipeContext {
            project_root: self.root.clone(),
            cancel: self.cancel.clone(),
            destination,
        })
    }

    /// The `[recipe.<id>]` table of the Recipe `id`, as written. The configuration gives one,
    /// empty if absent, for every Recipe it was told of.
    pub(crate) fn recipe_settings(&self, id: &str) -> Result<RawTable, Error> {
        self.recipes
            .get(id)
            .cloned()
            .ok_or_else(|| Error::Internal(format!("no settings were read for the Recipe {id}")))
    }

    /// The rules file, as `rulelink.toml` names it (relative to the project root), or the
    /// state of the Remote, for output.
    pub(crate) fn source_path(&self) -> Result<&Path, Error> {
        match &self.rules {
            Rules::Local { source_path, .. } => source_path
                .as_deref()
                .ok_or_else(|| Error::Internal("the Source has no path to show".to_owned())),
            Rules::Remote { label, .. } => Ok(label),
        }
    }

    pub(crate) fn scan_exclude(&self) -> Result<&ScanExclude, Error> {
        self.setting::<ScanExclude>()
    }

    pub(crate) fn check_levels(&self) -> Result<&Levels, Error> {
        match &self.rules {
            Rules::Local { .. } => Ok(self.setting::<CheckLevels>()?.levels()),
            Rules::Remote { levels, .. } => Ok(levels),
        }
    }

    fn setting<P: Property>(&self) -> Result<&P, Error> {
        Ok(self.settings.get::<P>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `init` writes must be accepted by the adapters it was written for.
    #[tokio::test]
    async fn an_initialised_project_opens_with_every_setting() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let cancel = CancellationToken::default();
        crate::init::init(dir.path(), "BR", &cancel)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let opened = Workspace::open(dir.path(), &cancel)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(opened.warnings.len(), 0);
        let project = opened.value;
        assert_eq!(project.id_prefix().map(IdPrefix::as_str).ok(), Some("BR"));
        assert_eq!(
            project.source_path().ok(),
            Some(Path::new(rulelink_config::DEFAULT_SOURCE_PATH))
        );
        assert!(project.scan_exclude().is_ok());
        assert!(project.check_levels().is_ok());
    }
}
