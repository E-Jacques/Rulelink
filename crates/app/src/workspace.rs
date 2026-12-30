//! A project whose `rulelink.toml` has been accepted. Every use case that needs the
//! configuration takes one, so it cannot run before the configuration is checked.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rulelink_adapter_json::JsonAdapter;
use rulelink_adapter_remote::{Connected, Notice, RemoteConfig, RemoteSettings};
use rulelink_adapter_scan_fs::{ScanExclude, ScanFsConfig};
use rulelink_adapter_sdk::{
    AdapterContext, CancellationToken, ConfigMap, ConfigResult, Property, RawTable, RecipeContext,
    SourceStorage, WithWarnings,
};
use rulelink_check::Levels;
use rulelink_config::{AdapterCatalog, SourceEntry, Storage};
use tokio::sync::Mutex;

use crate::project::{LocalProject, Project, RemoteProject};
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

/// Held while connecting. A process may open several projects: two on one Remote would renew
/// the same session at once, and the identity provider may refuse, or revoke, a token used
/// twice.
static CONNECTING: Mutex<()> = Mutex::const_new(());

/// Reads the state of the Remote, if `trusted` accepts it. Contacts nothing otherwise, nor
/// once `cancel` is set.
async fn connect_if(
    remote: RemoteSettings,
    trusted: impl Fn(&RemoteSettings) -> bool,
    cancel: &CancellationToken,
) -> Result<Connected, Error> {
    let _alone = CONNECTING.lock().await;
    if cancel.is_cancelled() {
        return Err(Error::Interrupted("the project was not opened".to_owned()));
    }
    if !trusted(&remote) {
        let url = remote.url.to_string();
        return Err(ConfigError::UnknownRemote { url }.into());
    }
    Ok(rulelink_adapter_remote::connect(remote).await?)
}

/// An open project: its root, its parsed settings and where its Rules are.
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    cancel: CancellationToken,
    settings: Arc<ConfigMap>,
    port: Box<dyn Project>,
    recipes: BTreeMap<&'static str, RawTable>,
    notices: Vec<Notice>,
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
        Self::open_if(root, cancel, |_| true).await
    }

    /// As [`open`](Self::open), for a program that opens a project nobody chose to trust, as
    /// an editor does with any folder: a Remote that nobody chose to use on this machine is
    /// not contacted.
    ///
    /// # Errors
    /// As [`open`](Self::open), and [`ConfigError::UnknownRemote`].
    pub async fn open_known(
        root: &Path,
        cancel: &CancellationToken,
    ) -> Result<WithWarnings<Self>, Error> {
        Self::open_if(root, cancel, rulelink_adapter_remote::is_known).await
    }

    /// Opens the project, if `trusted` accepts its Remote or it has none.
    async fn open_if(
        root: &Path,
        cancel: &CancellationToken,
        trusted: impl Fn(&RemoteSettings) -> bool,
    ) -> Result<WithWarnings<Self>, Error> {
        let (context, parsed) = load(root, cancel)?;
        let loaded = parsed.value;
        let settings = Arc::new(loaded.configuration);
        let mut notices = Vec::new();
        let port: Box<dyn Project> = match loaded.storage {
            Storage::Local {
                source,
                source_path,
            } => Box::new(LocalProject {
                source: Arc::from(source),
                source_path: source_path.map(|path| path.as_path().to_path_buf()),
                settings: Arc::clone(&settings),
            }),
            Storage::Remote => {
                let remote = RemoteSettings::from_config(&settings)?;
                let connected = connect_if(remote, trusted, cancel).await?;
                notices = connected.notices;
                Box::new(RemoteProject::new(
                    &context.project_root,
                    connected.remote,
                    connected.snapshot,
                ))
            }
        };
        Ok(WithWarnings {
            value: Self {
                root: context.project_root,
                cancel: context.cancel,
                settings,
                port,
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

    /// Whether the Rules are on a Remote, for wording.
    #[must_use]
    pub fn is_remote(&self) -> bool {
        self.port.is_remote()
    }

    /// Where the Rules and levels are, to read and write them.
    pub(crate) fn port(&self) -> &dyn Project {
        self.port.as_ref()
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn cancel(&self) -> &CancellationToken {
        &self.cancel
    }

    /// What a Recipe is given: the project root, the cancellation signal, and where the Rules
    /// it finds go.
    pub(crate) fn recipe_context(&self) -> Result<RecipeContext, Error> {
        Ok(RecipeContext {
            project_root: self.root.clone(),
            cancel: self.cancel.clone(),
            destination: self.port.destination()?,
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
        self.port.label()
    }

    pub(crate) fn scan_exclude(&self) -> Result<&ScanExclude, Error> {
        self.setting::<ScanExclude>()
    }

    pub(crate) fn check_levels(&self) -> Result<&Levels, Error> {
        self.port.levels()
    }

    fn setting<P: Property>(&self) -> Result<&P, Error> {
        Ok(self.settings.get::<P>()?)
    }
}

#[cfg(test)]
mod tests {
    use rulelink_config::{IdPrefix, RulesPrefix};

    use super::*;

    impl Workspace {
        fn id_prefix(&self) -> Result<&IdPrefix, Error> {
            Ok(self.setting::<RulesPrefix>()?.prefix())
        }
    }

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
