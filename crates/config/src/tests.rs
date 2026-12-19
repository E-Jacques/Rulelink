use async_trait::async_trait;
use rulelink_adapter_sdk::{
    RawValue, RuleReader, RuleWriter, StorageAdapter, StorageError, StorageErrorKind,
    StoredRuleSet, Warning, WriteOutcome,
};
use rulelink_model::{Rule, RuleId, RuleSet};

use super::*;

/// A property of the fake adapter, which warns each time it is written.
#[derive(Debug, PartialEq)]
struct Note(bool);

impl Property for Note {
    const KEY: &'static str = "source.note";

    fn parse(raw: Option<&RawValue>) -> ConfigResult<Self> {
        let mut parsed = WithWarnings::new(Self(raw.is_some()));
        if raw.is_some() {
            parsed
                .warnings
                .push(Warning::new(Self::KEY, "`source.note` is deprecated"));
        }
        Ok(parsed)
    }
}

#[derive(Debug)]
struct Fake;

impl StorageAdapter for Fake {
    fn create(table: RawTable, _: &AdapterContext) -> ConfigResult<Self> {
        let parsed = TableParser::new(table).property::<Note>().finish()?;
        Ok(WithWarnings {
            value: Self,
            warnings: parsed.warnings,
        })
    }
}

/// Loading a configuration must never touch the storage.
fn untouched() -> StorageError {
    StorageError::new(StorageErrorKind::ReadFailed, "fake", "touched")
}

#[async_trait]
impl RuleReader for Fake {
    async fn read_ruleset(&self) -> Result<StoredRuleSet, StorageError> {
        Err(untouched())
    }

    async fn read_rule(&self, _: &RuleId) -> Result<Option<Rule>, StorageError> {
        Err(untouched())
    }
}

#[async_trait]
impl RuleWriter for Fake {
    async fn init(&self) -> Result<(), StorageError> {
        Err(untouched())
    }

    async fn write_ruleset(&self, _: &RuleSet) -> Result<WriteOutcome, StorageError> {
        Err(untouched())
    }

    async fn write_rule(&self, _: &Rule) -> Result<WriteOutcome, StorageError> {
        Err(untouched())
    }
}

fn create_fake(table: RawTable, context: &AdapterContext) -> ConfigResult<Box<dyn SourceStorage>> {
    let parsed = Fake::create(table, context)?;
    Ok(WithWarnings {
        value: Box::new(parsed.value),
        warnings: parsed.warnings,
    })
}

/// A scanner without settings.
struct NoScan;

impl AdapterConfig for NoScan {
    fn kind(&self) -> &'static str {
        "none"
    }

    fn parse(&self, table: RawTable) -> ConfigResult<ConfigMap> {
        TableParser::new(table).finish()
    }
}

const CATALOG: AdapterCatalog<'static> = AdapterCatalog {
    sources: &[SourceEntry {
        kind: "json",
        create: create_fake,
    }],
    scanner: &NoScan,
    remote: &NoScan,
    recipes: &["jira-import"],
};

const VALID: &str = "version = 1\n[source]\nkind = \"json\"\n[rules]\nprefix = \"BR\"\n";

fn context(root: &std::path::Path) -> AdapterContext {
    AdapterContext {
        project_root: root.to_path_buf(),
        cancel: rulelink_adapter_sdk::CancellationToken::default(),
    }
}

fn parsed(text: &str) -> ConfigResult<Loaded> {
    parse(text, &context(std::path::Path::new(".")), CATALOG)
}

fn problems(text: &str) -> Vec<String> {
    let error = parsed(text).expect_err("refused");
    error.problems().map(|p| p.message.clone()).collect()
}

#[test]
fn every_property_is_declared() {
    let loaded = parsed(VALID).expect("valid").value;
    let map = loaded.configuration;
    assert!(map.get::<Version>().is_ok());
    assert_eq!(map.get::<SourceKind>().map(SourceKind::as_str), Ok("json"));
    assert_eq!(
        map.get::<RulesPrefix>().map(|p| p.prefix().as_str()),
        Ok("BR")
    );
    assert!(map.get::<CheckLevels>().is_ok());
    assert!(matches!(
        loaded.storage,
        Storage::Local {
            source_path: None,
            ..
        }
    ));
}

#[test]
fn each_recipe_table_is_kept_unchecked_for_its_recipe() {
    let text = format!("{VALID}[recipe.jira-import]\nanything = 1\n[recipe.x-mine]\na = 1\n");
    let loaded = parsed(&text).expect("valid").value;
    let empty = RawTable::new("recipe.jira-import", std::collections::BTreeMap::new());
    assert_ne!(loaded.recipes.get("jira-import"), Some(&empty));
    assert_eq!(loaded.recipes.len(), 1);
    // Absent, it is empty: the Recipe decides what is required.
    let absent = parsed(VALID).expect("valid").value.recipes;
    assert_eq!(absent.get("jira-import"), Some(&empty));
}

#[test]
fn a_table_for_an_unknown_recipe_is_refused_with_a_suggestion() {
    let found = problems(&format!("{VALID}[recipe.jira-imprt]\nurl = 1\n"));
    assert_eq!(
        found,
        ["unknown section or key `recipe.jira-imprt`; did you mean `recipe.jira-import`?"]
    );
    let found = problems(&format!("recipe = 1\n{VALID}"));
    assert_eq!(found, ["`recipe` must be a section, found a number"]);
}

#[test]
fn a_warning_of_an_adapter_comes_with_what_is_loaded() {
    let text = VALID.replace("[source]", "[source]\nnote = 1");
    let accepted = parsed(&text).expect("valid");
    assert_eq!(accepted.warnings.len(), 1);
}

#[test]
fn independent_problems_are_all_reported() {
    let text = "version = 1\n[source]\nkind = \"json\"\nbad = 1\n[rules]\nprefix = \"bad\"\n[scan]\nz = 1\n[check.levels]\nnope = \"off\"\n";
    let found = problems(text);
    assert_eq!(found.len(), 4, "{found:?}");
}

#[test]
fn invalid_toml_and_the_version_are_reported_alone() {
    assert_eq!(problems("not toml {").len(), 1);
    assert_eq!(problems(""), ["missing `version`"]);
    assert_eq!(
        problems("version = 2\nzzz = 1\n"),
        ["unsupported version 2, expected 1"]
    );
    assert_eq!(
        problems("version = 99999999999999999999\n"),
        ["unsupported version 99999999999999999999, expected 1"]
    );
}

#[test]
fn a_name_written_twice_is_invalid_toml() {
    let found = problems("version = 1\nversion = 1\n");
    assert!(found[0].contains("duplicate"), "{found:?}");
}

#[test]
fn an_unknown_kind_lists_the_available_ones_and_leaves_its_keys_unchecked() {
    let text = VALID.replace("\"json\"", "\"csv\"\nwhatever = 1");
    assert_eq!(
        problems(&text),
        ["unsupported `source.kind` \"csv\", only \"json\" is available"]
    );
}

#[test]
fn numbers_are_read_in_any_base() {
    assert!(parsed(&VALID.replace("version = 1", "version = 0x1")).is_ok());
}

#[test]
fn every_refused_level_is_reported() {
    let text = format!("{VALID}[check.levels]\nnope = \"off\"\norphan-rule = 1\n");
    let found = problems(&text);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("`check.levels.nope`: "), "{found:?}");
    assert!(found[1].contains("found a number"), "{found:?}");
}

#[test]
fn one_problem_stays_on_the_line_and_several_are_listed_below() {
    let invalid = |text: &str| Error::Invalid(parsed(text).expect_err("refused"));
    assert_eq!(
        invalid("").to_string(),
        "invalid rulelink.toml: missing `version`"
    );
    assert!(
        invalid("version = 1\n")
            .to_string()
            .starts_with("invalid rulelink.toml:\n  - ")
    );
}

#[test]
fn text_of_the_file_cannot_add_lines_to_a_message() {
    for text in [
        format!("{VALID}[check.levels]\n\"a\\nb\" = \"off\"\n"),
        format!("{VALID}[check.levels]\norphan-rule = \"x\\ny\"\n"),
        VALID.replace("\"BR\"", "\"a\\nb\""),
        VALID.replace("\"json\"", "\"c\\nsv\""),
    ] {
        for message in problems(&text) {
            assert!(!message.contains('\n'), "{text}: {message}");
        }
    }
}

#[test]
fn a_typo_of_version_or_kind_is_named_with_the_missing_key() {
    assert_eq!(
        problems(&VALID.replace("version", "verion")),
        [
            "missing `version`",
            "unknown section or key `verion`; did you mean `version`?"
        ]
    );
    assert_eq!(
        problems(&VALID.replace("kind", "knd")),
        [
            "missing `source.kind`",
            "unknown section or key `source.knd`; did you mean `source.kind`?"
        ]
    );
}

#[test]
fn a_key_close_to_one_parsed_early_or_reserved_gets_a_suggestion() {
    for (text, meant) in [
        (format!("versions = 1\n{VALID}"), "`version`?"),
        (
            VALID.replace("[source]", "[source]\nkinds = 1"),
            "`source.kind`?",
        ),
        (format!("{VALID}[adapter.x]\n"), "`adapters`?"),
    ] {
        let found = problems(&text);
        assert!(found[0].ends_with(meant), "{text}: {found:?}");
    }
}

#[test]
fn an_extension_name_is_accepted_among_the_levels() {
    let text = format!("{VALID}[check.levels]\nx-note = \"why\"\n");
    assert!(parsed(&text).is_ok());
}

#[test]
fn missing_file_points_to_init() {
    let dir = std::env::temp_dir().join("rulelink-config-missing-test");
    let err = load(&context(&dir), CATALOG)
        .expect_err("no config in an empty directory")
        .to_string();
    assert!(err.contains("rulelink init"), "{err}");
}

const REMOTE: &str = "version = 1\n[remote]\n";

#[test]
fn a_remote_needs_no_source_and_no_prefix() {
    let loaded = parsed(REMOTE).expect("valid").value;
    assert!(matches!(loaded.storage, Storage::Remote));
    assert!(loaded.configuration.get::<RulesPrefix>().is_err());
}

#[test]
fn the_settings_a_remote_holds_are_refused_next_to_it() {
    let text = format!(
        "{REMOTE}[source]\nkind = \"json\"\n[rules]\nprefix = \"BR\"\n[check.levels]\norphan-rule = \"off\"\n"
    );
    let found = problems(&text);
    assert_eq!(found.len(), 3, "{found:?}");
    for named in ["`[source]`", "`rules.prefix`", "`[check.levels]`"] {
        assert!(
            found
                .iter()
                .any(|p| p.starts_with(named) && p.contains("[remote]")),
            "{named}: {found:?}"
        );
    }
    assert_eq!(problems(&format!("{REMOTE}[rules]\nbogus = 1\n")).len(), 1);
}
