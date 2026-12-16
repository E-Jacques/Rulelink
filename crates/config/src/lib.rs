//! Project discovery and configuration (rulelink.toml).
//!
//! This crate reads the file and owns the settings that no adapter owns. The caller passes
//! the adapters, which check their own sections, so this crate depends on none of them.

mod error;
mod properties;
mod raw;

use std::collections::BTreeMap;

use rulelink_adapter_sdk::{
    AdapterConfig, AdapterContext, ConfigError, ConfigMap, ConfigResult, Problem, ProjectPath,
    Property, RawTable, SourceStorage, TableParser, WithWarnings, combine,
};

pub use error::Error;
pub use properties::{CheckLevels, RulesPrefix, SourceKind, Version};
pub use rulelink_model::{DEFAULT_ID_PREFIX, IdPrefix};

/// Name of the configuration file at the project root.
pub const CONFIG_FILE: &str = "rulelink.toml";
/// Default location of the Source, relative to the project root (always `/`-separated).
pub const DEFAULT_SOURCE_PATH: &str = "rules/rules.json";
/// Template of the `rulelink.toml` written by `init`, embedded at compile time.
const INITIAL_TEMPLATE: &str = include_str!("../templates/rulelink.toml");

/// Renders the `rulelink.toml` written by `init`.
#[must_use]
pub fn render_initial(prefix: &IdPrefix) -> String {
    INITIAL_TEMPLATE
        .replace("{{source_path}}", DEFAULT_SOURCE_PATH)
        .replace("{{id_prefix}}", prefix.as_str())
}

/// Builds a Source adapter from the settings of `[source]` apart from `kind`.
pub type CreateSource = fn(RawTable, &AdapterContext) -> ConfigResult<Box<dyn SourceStorage>>;

/// One kind of Source that `source.kind` accepts.
#[derive(Clone, Copy)]
pub struct SourceEntry {
    /// The value of `source.kind` that selects it.
    pub kind: &'static str,
    /// The [`StorageAdapter::create`](rulelink_adapter_sdk::StorageAdapter::create) of its
    /// adapter.
    pub create: CreateSource,
}

/// The adapters whose settings `rulelink.toml` may hold.
#[derive(Clone, Copy)]
pub struct AdapterCatalog<'a> {
    /// One for each kind `source.kind` accepts.
    pub sources: &'a [SourceEntry],
    /// The adapter that scans the code; it parses `[scan]`.
    pub scanner: &'a dyn AdapterConfig,
    /// The adapter that reaches a Remote; it parses `[remote]`.
    pub remote: &'a dyn AdapterConfig,
    /// The identifier of each Recipe: `[recipe.<id>]` may hold its settings.
    pub recipes: &'a [&'static str],
}

/// What an accepted `rulelink.toml` gives.
#[derive(Debug)]
pub struct Loaded {
    /// The settings, read by property type: [`Version`], then [`SourceKind`], [`RulesPrefix`]
    /// and [`CheckLevels`] for a local Source or the properties of the Remote adapter, then
    /// those of the scanner. Those of the Source adapter stay inside it.
    pub configuration: ConfigMap,
    /// Where the Rules and the levels are.
    pub storage: Storage,
    /// The `[recipe.<id>]` table of each Recipe that has one, unchecked: the Recipe checks
    /// its own when it runs, so that a wrong one stops no other command.
    pub recipes: BTreeMap<&'static str, RawTable>,
}

/// Where the Rules and the levels of the project are.
#[derive(Debug)]
pub enum Storage {
    /// In the project: the Source and `[check.levels]`.
    Local {
        /// The Source adapter that `source.kind` selects.
        source: Box<dyn SourceStorage>,
        /// `source.path` as written, for output that names the rules file. `None` if the
        /// Source has no such setting. Only its adapter decides whether it is valid.
        source_path: Option<ProjectPath>,
    },
    /// On the Remote `[remote]` names: its settings are in the configuration.
    Remote,
}

/// Reads `rulelink.toml` in the project root of `context`, lets each owner check its
/// settings and creates the Source adapter.
///
/// ```no_run
/// # fn demo(
/// #     catalog: rulelink_config::AdapterCatalog<'_>,
/// #     context: rulelink_adapter_sdk::AdapterContext,
/// # ) -> Result<(), Box<dyn std::error::Error>> {
/// let loaded = rulelink_config::load(&context, catalog)?.value;
/// let prefix = loaded.configuration.get::<rulelink_config::RulesPrefix>()?;
/// println!("{}", prefix.prefix().as_str());
/// # Ok(())
/// # }
/// ```
///
/// # Errors
/// [`Error::NotFound`], [`Error::Unreadable`], or [`Error::Invalid`] holding every problem
/// found. Invalid TOML and an unsupported `version` are reported alone.
pub fn load(
    context: &AdapterContext,
    catalog: AdapterCatalog<'_>,
) -> Result<WithWarnings<Loaded>, Error> {
    let path = context.project_root.join(CONFIG_FILE);
    let text = std::fs::read_to_string(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::NotFound(path.clone()),
        _ => Error::Unreadable {
            path: path.clone(),
            message: e.to_string(),
        },
    })?;
    parse(&text, context, catalog).map_err(Error::Invalid)
}

/// The Source adapter and the path written for it, once `[source]` is accepted.
type Source = (Box<dyn SourceStorage>, Option<ProjectPath>);

fn parse(
    text: &str,
    context: &AdapterContext,
    catalog: AdapterCatalog<'_>,
) -> ConfigResult<Loaded> {
    let mut root =
        raw::root(text).map_err(|e| ConfigError::new(Problem::verbatim(e.to_string())))?;
    // Nothing else can be trusted in a file of another version.
    let version = parse_first::<Version>(&mut root, "version")?;
    let remote = root.contains("remote");
    let mut created = None;
    let mut recipes = BTreeMap::new();
    let parser = TableParser::new(root);
    let parser = if remote {
        remote_sections(parser, catalog.remote)
    } else {
        parser
            .section("source", |table| {
                parse_source(table, context, catalog, &mut created)
            })
            .section("rules", |table| {
                TableParser::new(table).property::<RulesPrefix>().finish()
            })
            .section("check", |table| {
                TableParser::new(table).property::<CheckLevels>().finish()
            })
    };
    let rest = parser
        .section("scan", |table| catalog.scanner.parse(table))
        .section("recipe", |table| {
            parse_recipes(table, catalog.recipes, &mut recipes)
        })
        .reserved("adapters")
        .finish();
    let parsed = combine(Ok(version), rest)?;
    Ok(WithWarnings {
        value: Loaded {
            configuration: parsed.value,
            storage: storage(remote, created)?,
            recipes,
        },
        warnings: parsed.warnings,
    })
}

/// `[remote]`, and the settings the Remote holds instead, which are refused.
fn remote_sections(parser: TableParser, remote: &dyn AdapterConfig) -> TableParser {
    parser
        .section("remote", |table| remote.parse(table))
        .section("source", |table| held_by_remote(table, None))
        .section("rules", |table| held_by_remote(table, Some("prefix")))
        .section("check", |table| held_by_remote(table, Some("levels")))
}

/// Where the Rules are, once the configuration is accepted: on the Remote, or in the Source
/// `[source]` created.
fn storage(remote: bool, created: Option<Source>) -> Result<Storage, ConfigError> {
    if remote {
        return Ok(Storage::Remote);
    }
    // An accepted `[source]` created an adapter: its absence would be a bug.
    let (source, source_path) = created
        .ok_or_else(|| ConfigError::new(Problem::new("source", "no Source adapter was created")))?;
    Ok(Storage::Local {
        source,
        source_path,
    })
}

/// `[source]` (`key` `None`), `rules.prefix` or `check.levels` next to `[remote]`: refused,
/// as the Remote holds it. The other keys of `[rules]` and `[check]` are checked as usual
/// (there are none).
fn held_by_remote(table: RawTable, key: Option<&'static str>) -> ConfigResult<ConfigMap> {
    let refused = |written: &str, holds: &str| {
        let key = written.trim_matches(['[', ']']);
        let message = format!(
            "`{written}` cannot be used with `[remote]`: the Remote holds {holds}; remove `{written}`"
        );
        ConfigError::new(Problem::new(key, message))
    };
    match key {
        None if table.is_empty() => nothing(),
        None => Err(refused("[source]", "the Rules")),
        Some(name) => {
            let present = table.contains(name);
            let rest = TableParser::new(table).reserved(name).finish();
            match (present, name) {
                (false, _) => rest,
                (true, "prefix") => combine(
                    Err(refused(
                        "rules.prefix",
                        "the Identifiers and allocates them",
                    )),
                    rest,
                ),
                (true, _) => combine(
                    Err(refused("[check.levels]", "the levels of the Findings")),
                    rest,
                ),
            }
        }
    }
}

/// `[recipe]`: one table per Recipe of `known`, kept in `tables` as written. A name that is
/// no Recipe is refused, with the closest identifier suggested.
fn parse_recipes(
    table: RawTable,
    known: &[&'static str],
    tables: &mut BTreeMap<&'static str, RawTable>,
) -> ConfigResult<ConfigMap> {
    let mut parser = TableParser::new(table);
    for &id in known {
        parser = parser.section(id, |table| {
            tables.insert(id, table);
            nothing()
        });
    }
    parser.finish()
}

/// No setting: what a section read by someone else gives here.
fn nothing() -> ConfigResult<ConfigMap> {
    TableParser::new(RawTable::new("", BTreeMap::new())).finish()
}

/// Parses `P`, named `name` in `table`, before the rest of the table. If it is refused, the
/// error also names a misspelling of it, as the other names will not be checked.
fn parse_first<P: Property>(table: &mut RawTable, name: &'static str) -> ConfigResult<ConfigMap> {
    let apart = table.split_off(name);
    TableParser::new(apart)
        .property::<P>()
        .finish()
        .map_err(|error| error.with(table.misspelling_of(name)))
}

/// `[source]`: `kind` first, as it chooses whose `create` receives the other keys. If it is
/// refused, they are left unchecked. The adapter goes to `created`.
fn parse_source(
    mut table: RawTable,
    context: &AdapterContext,
    catalog: AdapterCatalog<'_>,
    created: &mut Option<Source>,
) -> ConfigResult<ConfigMap> {
    let mut kind = parse_first::<SourceKind>(&mut table, "kind")?;
    let entry = selected(&kind.value, catalog)?;
    // The one place where something else than the adapter reads one of its settings: output
    // names the rules file.
    let path = table
        .text("path")
        .and_then(|raw| ProjectPath::parse(raw).ok());
    let adapter = (entry.create)(table, context)?;
    kind.warnings.extend(adapter.warnings);
    *created = Some((adapter.value, path));
    Ok(kind)
}

fn selected(kind: &ConfigMap, catalog: AdapterCatalog<'_>) -> Result<SourceEntry, ConfigError> {
    let refused = |message: String| ConfigError::new(Problem::new(SourceKind::KEY, message));
    let kind = kind
        .get::<SourceKind>()
        .map_err(|e| refused(e.to_string()))?
        .as_str();
    catalog
        .sources
        .iter()
        .copied()
        .find(|entry| entry.kind == kind)
        .ok_or_else(|| {
            refused(format!(
                "unsupported `{}` \"{}\", {}",
                SourceKind::KEY,
                kind.escape_debug(),
                available(catalog.sources)
            ))
        })
}

fn available(sources: &[SourceEntry]) -> String {
    let kinds: Vec<String> = sources
        .iter()
        .map(|entry| format!("\"{}\"", entry.kind))
        .collect();
    match kinds.as_slice() {
        [only] => format!("only {only} is available"),
        _ => format!("expected one of: {}", kinds.join(", ")),
    }
}

#[cfg(test)]
mod tests;
