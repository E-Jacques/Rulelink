//! A project whose `rulelink.toml` has been accepted. Every use case that needs the
//! configuration takes one, so it cannot run before the configuration is checked.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rulelink_adapter_json::JsonAdapter;
use rulelink_adapter_scan_fs::{ScanExclude, ScanFsConfig};
use rulelink_adapter_sdk::{
    AdapterContext, CancellationToken, ConfigMap, ConfigResult, Property, RawTable, RecipeContext,
    SourceStorage, WithWarnings,
};
use rulelink_check::Levels;
use rulelink_config::{AdapterCatalog, CheckLevels, IdPrefix, RulesPrefix, SourceEntry};

use crate::Error;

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
    // Set when opening: the Recipes are listed by the `recipe` module.
    recipes: &[],
};

/// An open project: its root, its parsed settings and its Source.
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    cancel: CancellationToken,
    settings: ConfigMap,
    source: Arc<dyn SourceStorage>,
    source_path: Option<PathBuf>,
    recipes: BTreeMap<&'static str, RawTable>,
}

impl Workspace {
    /// Reads and checks all of `rulelink.toml` in `root`, and returns the project with what
    /// to warn about before using it.
    ///
    /// # Errors
    /// [`Error::Config`] for a missing, unreadable or invalid `rulelink.toml`.
    pub fn open(root: &Path, cancel: &CancellationToken) -> Result<WithWarnings<Self>, Error> {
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
        let loaded = parsed.value;
        Ok(WithWarnings {
            value: Self {
                root: context.project_root,
                cancel: context.cancel,
                settings: loaded.configuration,
                source: Arc::from(loaded.source),
                source_path: loaded.source_path.map(|path| path.as_path().to_path_buf()),
                recipes: loaded.recipes,
            },
            warnings: parsed.warnings,
        })
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn id_prefix(&self) -> Result<&IdPrefix, Error> {
        Ok(self.setting::<RulesPrefix>()?.prefix())
    }

    pub(crate) fn source(&self) -> &dyn SourceStorage {
        self.source.as_ref()
    }

    pub(crate) fn cancel(&self) -> &CancellationToken {
        &self.cancel
    }

    /// What a Recipe is given: the project root, the cancellation signal, the Source and the
    /// Identifier prefix.
    pub(crate) fn recipe_context(&self) -> Result<RecipeContext, Error> {
        Ok(RecipeContext {
            project_root: self.root.clone(),
            cancel: self.cancel.clone(),
            source: Arc::clone(&self.source),
            id_prefix: self.id_prefix()?.clone(),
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

    /// The rules file, as `rulelink.toml` names it (relative to the project root), for output.
    pub(crate) fn source_path(&self) -> Result<&Path, Error> {
        self.source_path
            .as_deref()
            .ok_or_else(|| Error::Internal("the Source has no path to show".to_owned()))
    }

    pub(crate) fn scan_exclude(&self) -> Result<&ScanExclude, Error> {
        self.setting::<ScanExclude>()
    }

    pub(crate) fn check_levels(&self) -> Result<&Levels, Error> {
        Ok(self.setting::<CheckLevels>()?.levels())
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
        let opened = Workspace::open(dir.path(), &cancel).unwrap_or_else(|e| panic!("{e}"));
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
