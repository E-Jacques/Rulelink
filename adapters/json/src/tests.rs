use rulelink_adapter_sdk::StorageErrorKind as Kind;
use rulelink_model::{IdPrefix, RuleDraft, RuleStatus};

use super::*;

fn adapter(dir: &tempfile::TempDir) -> JsonAdapter {
    JsonAdapter {
        path: dir.path().join("rules.json"),
    }
}

fn temp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"))
}

fn put_text(adapter: &JsonAdapter, text: &str) {
    fs::write(&adapter.path, text).unwrap_or_else(|e| panic!("{e}"));
}

fn text_of(adapter: &JsonAdapter) -> String {
    fs::read_to_string(&adapter.path).unwrap_or_default()
}

fn files(dir: &tempfile::TempDir) -> usize {
    fs::read_dir(dir.path()).map_or(0, Iterator::count)
}

fn one_rule() -> (RuleSet, RuleId) {
    let mut set = RuleSet::empty();
    let draft =
        RuleDraft::new("T", "S", &[], None, &[], &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    let id = set
        .add(&IdPrefix::default(), draft)
        .unwrap_or_else(|e| panic!("{e}"));
    (set, id)
}

async fn kind_of_read(adapter: &JsonAdapter) -> Kind {
    let error = adapter.read_ruleset().await.expect_err("refused");
    error.kind().clone()
}

async fn stored(adapter: &JsonAdapter) -> StoredRuleSet {
    adapter.read_ruleset().await.expect("readable")
}

#[tokio::test]
async fn init_creates_an_empty_source_and_its_directories() {
    let dir = temp();
    let adapter = JsonAdapter {
        path: dir.path().join("a/b/rules.json"),
    };
    assert_eq!(adapter.init().await, Ok(()));
    let expected = RuleSet {
        schema: Some(SCHEMA_URL.into()),
        ..RuleSet::empty()
    };
    assert_eq!(text_of(&adapter), expected.to_canonical());
}

#[tokio::test]
async fn init_refuses_an_existing_file_and_leaves_it_alone() {
    let dir = temp();
    let adapter = adapter(&dir);
    put_text(&adapter, "mine");
    let error = adapter.init().await.expect_err("refused");
    assert_eq!(error.kind(), &Kind::AlreadyExists);
    assert_eq!(text_of(&adapter), "mine");
}

#[tokio::test]
async fn init_under_a_file_fails_to_write() {
    let dir = temp();
    put_text(&adapter(&dir), "a file");
    let under = JsonAdapter {
        path: dir.path().join("rules.json/rules.json"),
    };
    let error = under.init().await.expect_err("refused");
    assert_eq!(error.kind(), &Kind::WriteFailed);
}

#[tokio::test]
async fn a_written_rule_set_reads_back_and_leaves_no_temporary_file() {
    let dir = temp();
    let adapter = adapter(&dir);
    let (set, id) = one_rule();
    assert_eq!(adapter.write_ruleset(&set).await, Ok(WriteOutcome::Changed));
    assert_eq!(
        stored(&adapter).await,
        StoredRuleSet {
            rules: set.clone(),
            canonical: true
        }
    );
    assert_eq!(
        adapter.read_rule(&id).await,
        Ok(set.find(&id).ok().flatten().cloned())
    );
    assert_eq!(files(&dir), 1);
}

#[tokio::test]
async fn writing_a_missing_source_creates_its_directories() {
    let dir = temp();
    let adapter = JsonAdapter {
        path: dir.path().join("a/b/rules.json"),
    };
    let set = RuleSet::empty();
    assert_eq!(adapter.write_ruleset(&set).await, Ok(WriteOutcome::Changed));
    assert_eq!(text_of(&adapter), set.to_canonical());
}

#[tokio::test]
async fn a_rule_that_does_not_exist_is_none_not_an_error() {
    let dir = temp();
    let adapter = adapter(&dir);
    put_text(&adapter, "{\"format\":1}");
    let missing = RuleId("RULE-999".to_owned());
    assert_eq!(adapter.read_rule(&missing).await, Ok(None));
}

#[tokio::test]
async fn writing_normalises_once_then_does_not_touch_the_file() {
    let dir = temp();
    let adapter = adapter(&dir);
    put_text(&adapter, "{\"format\":1}");
    let set = RuleSet::empty();
    assert_eq!(adapter.write_ruleset(&set).await, Ok(WriteOutcome::Changed));
    let modified = || fs::metadata(&adapter.path).and_then(|m| m.modified()).ok();
    let before = modified();
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(
        adapter.write_ruleset(&set).await,
        Ok(WriteOutcome::Unchanged)
    );
    assert_eq!(modified(), before);
    assert_eq!(files(&dir), 1);
}

#[tokio::test]
async fn write_rule_replaces_the_rule_and_keeps_it_once_retired() {
    let dir = temp();
    let adapter = adapter(&dir);
    let (set, id) = one_rule();
    adapter.write_ruleset(&set).await.expect("written");
    let mut rule = set.find(&id).ok().flatten().cloned().expect("present");
    rule.status = RuleStatus::Rejected;
    assert_eq!(adapter.write_rule(&rule).await, Ok(WriteOutcome::Changed));
    assert_eq!(adapter.write_rule(&rule).await, Ok(WriteOutcome::Unchanged));
    let saved = stored(&adapter).await.rules;
    assert_eq!(saved.rules.len(), 1);
    assert_eq!(saved.rules[0].status, RuleStatus::Rejected);
}

#[tokio::test]
async fn write_rule_refuses_to_bring_a_retired_rule_back_into_use() {
    let dir = temp();
    let adapter = adapter(&dir);
    let (mut set, id) = one_rule();
    let rule = set.find(&id).ok().flatten().cloned().expect("present");
    set.rules[0].status = RuleStatus::Rejected;
    adapter.write_ruleset(&set).await.expect("written");
    let before = text_of(&adapter);
    let error = adapter.write_rule(&rule).await.expect_err("refused");
    assert_eq!(error.kind(), &Kind::Refused);
    assert_eq!(text_of(&adapter), before);
}

#[tokio::test]
async fn read_rule_finds_the_content_invalid_when_two_rules_share_the_identifier() {
    let dir = temp();
    let adapter = adapter(&dir);
    let (mut set, id) = one_rule();
    set.rules.push(set.rules[0].clone());
    adapter.write_ruleset(&set).await.expect("written");
    let error = adapter.read_rule(&id).await.expect_err("refused");
    assert_eq!(error.kind(), &Kind::Invalid);
    assert!(error.to_string().contains(&id.0), "{error}");
}

#[tokio::test]
async fn write_rule_finds_the_content_invalid_when_two_rules_share_the_identifier() {
    let dir = temp();
    let adapter = adapter(&dir);
    let (mut set, id) = one_rule();
    let rule = set.find(&id).ok().flatten().cloned().expect("present");
    set.rules.push(rule.clone());
    adapter.write_ruleset(&set).await.expect("written");
    let before = text_of(&adapter);
    let error = adapter.write_rule(&rule).await.expect_err("refused");
    assert_eq!(error.kind(), &Kind::Invalid);
    assert!(error.to_string().contains(&id.0), "{error}");
    assert_eq!(text_of(&adapter), before);
}

#[tokio::test]
async fn unknown_fields_are_a_wrong_shape_with_its_line() {
    let dir = temp();
    let adapter = adapter(&dir);
    put_text(&adapter, "{\"format\": 1, \"mine\": true}");
    let error = adapter.read_ruleset().await.expect_err("refused");
    let Kind::WrongShape { detail, line } = error.kind() else {
        panic!("{error}");
    };
    assert_eq!(*line, Some(1));
    assert!(
        error
            .to_string()
            .ends_with(&format!("is invalid: {detail}")),
        "{error}"
    );
}

#[tokio::test]
async fn a_read_says_whether_the_file_is_canonical() {
    let dir = temp();
    let adapter = adapter(&dir);
    for (text, expected) in [
        ("{\"format\":1}".to_owned(), false),
        (RuleSet::empty().to_canonical(), true),
    ] {
        put_text(&adapter, &text);
        assert_eq!(stored(&adapter).await.canonical, expected);
    }
}

#[tokio::test]
async fn a_format_too_large_for_this_tool_is_unsupported_not_misshapen() {
    let dir = temp();
    let adapter = adapter(&dir);
    put_text(&adapter, "{\"format\": 4294967297}");
    let error = adapter.read_ruleset().await.expect_err("refused");
    assert_eq!(error.kind(), &Kind::Invalid);
    assert!(error.to_string().contains("unsupported format"), "{error}");
}

#[tokio::test]
async fn a_byte_order_mark_is_refused() {
    let dir = temp();
    let adapter = adapter(&dir);
    put_text(&adapter, "\u{FEFF}{\"format\":1}");
    assert_eq!(kind_of_read(&adapter).await, Kind::Invalid);
}

#[tokio::test]
async fn missing_unreadable_and_invalid_are_distinguished() {
    let dir = temp();
    let adapter = adapter(&dir);
    assert_eq!(kind_of_read(&adapter).await, Kind::NotFound);
    put_text(&adapter, "{ nope");
    assert_eq!(kind_of_read(&adapter).await, Kind::Invalid);
    let directory = JsonAdapter {
        path: dir.path().to_owned(),
    };
    assert_eq!(kind_of_read(&directory).await, Kind::ReadFailed);
}

#[tokio::test]
async fn a_file_that_is_not_utf8_is_invalid() {
    let dir = temp();
    let adapter = adapter(&dir);
    fs::write(&adapter.path, b"{\"format\":1,\xff}").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(kind_of_read(&adapter).await, Kind::Invalid);
}

/// Whatever a caller did before, content that is not a Rule set is never lost to a write.
#[tokio::test]
async fn writing_never_replaces_content_that_cannot_be_read() {
    let dir = temp();
    let adapter = adapter(&dir);
    for content in [
        &b"<<<<<<< HEAD"[..],
        b"{\"format\": 9}",
        b"{\"format\": 1, \"mine\": true}",
        b"\xff",
    ] {
        fs::write(&adapter.path, content).unwrap_or_else(|e| panic!("{e}"));
        let refused = adapter
            .write_ruleset(&RuleSet::empty())
            .await
            .expect_err("refused");
        let read = adapter.read_ruleset().await.expect_err("unreadable");
        assert_eq!(refused, read);
        assert_eq!(fs::read(&adapter.path).unwrap_or_default(), content);
    }
}

#[tokio::test]
async fn an_error_names_the_storage() {
    let dir = temp();
    let adapter = adapter(&dir);
    let error = adapter.read_ruleset().await.expect_err("missing");
    assert_eq!(error.location(), adapter.path.display().to_string());
    assert!(
        error.to_string().ends_with("rules.json not found"),
        "{error}"
    );
}
