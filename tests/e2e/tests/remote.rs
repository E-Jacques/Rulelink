//! A project that delegates its Source, its levels and its results to a Remote: configuration,
//! reading, the cache, writes, Recipes, `check` results and mismatches, against a fake Remote
//! that follows the published contract.

#[path = "support/fake_remote.rs"]
mod fake_remote;

use fake_remote::{FakeRemote, PROJECT, RemoteRepo, TENANT, TOKEN};
use serde_json::{Value, json};

fn assert_ok(run: &rulelink_e2e::Run) {
    assert_eq!(
        run.code, 0,
        "stdout: {}\nstderr: {}",
        run.stdout, run.stderr
    );
}

// --- Configuration ---------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn documented_example_reads_the_rules_of_the_remote() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    let run = repo.run(&["rules", "list"]);
    assert_ok(&run);
    assert!(run.stdout.contains("PAY-001"), "{}", run.stdout);
    assert_eq!(run.stderr, "");
    // Nothing is written in the repository.
    assert_eq!(repo.repo.read("rules/rules.json"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_local_policy_next_to_a_remote_is_refused_naming_the_setting() {
    let remote = FakeRemote::start().await;
    let cases = [
        (
            "[source]\nkind = \"json\"\npath = \"rules/rules.json\"\n",
            "`[source]`",
        ),
        ("[rules]\nprefix = \"PAY\"\n", "`rules.prefix`"),
        (
            "[check.levels]\norphan-rule = \"error\"\n",
            "`[check.levels]`",
        ),
    ];
    for (local, named) in cases {
        let config = format!("version = 1\n\n{}\n{local}", remote.section());
        let repo = RemoteRepo::with_config(&config);
        let run = repo.run(&["rules", "list"]);
        assert_eq!(run.code, 2, "{local}: {}", run.stderr);
        assert!(run.stderr.contains(named), "{local}: {}", run.stderr);
        assert!(run.stderr.contains("[remote]"), "{}", run.stderr);
    }
    assert_eq!(remote.requests().await, Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_remote_section_is_a_configuration_error() {
    let cases = [
        (
            "url = \"ftp://rules.acme.io\"\ntenant = \"acme\"\nproject = \"p\"",
            "remote.url",
        ),
        (
            "url = \"http://rules.acme.io\"\ntenant = \"acme\"\nproject = \"p\"",
            "remote.url",
        ),
        (
            "url = \"https://rules.acme.io\"\ntenant = \"a b\"\nproject = \"p\"",
            "remote.tenant",
        ),
        (
            "url = \"https://rules.acme.io\"\ntenant = \"acme\"",
            "remote.project",
        ),
    ];
    for (section, key) in cases {
        let repo = RemoteRepo::with_config(&format!("version = 1\n[remote]\n{section}\n"));
        let run = repo.run(&["rules", "list"]);
        assert_eq!(run.code, 2, "{section}: {}", run.stderr);
        assert!(run.stderr.contains(key), "{section}: {}", run.stderr);
    }
}

// --- Reading and the cache -----------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn explain_and_where_use_the_rules_on_the_remote() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    repo.repo.write("src/refund.rs", "// @rule PAY-001\n");
    let run = repo.run(&["where", "PAY-001"]);
    assert_ok(&run);
    assert!(run.stdout.contains("src/refund.rs:1"), "{}", run.stdout);
    let run = repo.run(&["explain", "PAY-001"]);
    assert_ok(&run);
    assert!(run.stdout.contains("A refund never exceeds the payment."));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cache_is_kept_outside_the_repository_and_used_offline_with_its_date() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    assert_ok(&repo.run(&["rules", "list"]));
    let cached = repo.cache_files();
    assert_eq!(cached.len(), 1, "{cached:?}");
    assert!(
        cached[0].contains(TENANT) && cached[0].contains(PROJECT),
        "{cached:?}"
    );
    let url = remote.url();
    drop(remote);

    let run = repo.run(&["rules", "list"]);
    assert_ok(&run);
    assert!(run.stdout.contains("PAY-001"), "{}", run.stdout);
    let warning = format!("rulelink: warning: the Remote {url} cannot be reached");
    assert!(run.stderr.starts_with(&warning), "{}", run.stderr);
    assert!(
        run.stderr.contains("using the Rules and levels read on 20"),
        "{}",
        run.stderr
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_network_and_no_cache_a_command_stops_with_exit_code_4() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    drop(remote);
    let run = repo.run(&["rules", "list"]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains("cannot be reached"), "{}", run.stderr);
    assert!(run.stderr.contains("no state"), "{}", run.stderr);
    assert!(run.stderr.contains("connect"), "{}", run.stderr);
    assert_eq!(run.stdout, "");
}

// --- Writes ------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn rules_add_lets_the_remote_allocate_the_identifier_and_refreshes_the_cache() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    let run = repo.run(&[
        "rules",
        "add",
        "--title",
        "Caps",
        "--statement",
        "A discount is capped.",
    ]);
    assert_ok(&run);
    assert_eq!(run.stdout, "Created PAY-002 (proposed)\n");
    assert_eq!(remote.rules().len(), 2);
    // Offline right after: the new Rule is known, so its Annotation is not unknown.
    drop(remote);
    repo.repo.write("src/discount.rs", "// @rule PAY-002\n");
    let run = repo.run(&["where", "PAY-002"]);
    assert_ok(&run);
    assert!(run.stdout.contains("src/discount.rs:1"), "{}", run.stdout);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transition_writes_the_changed_rule_through_the_remote() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    assert_ok(&repo.run(&["rules", "add", "--title", "T", "--statement", "S."]));
    let run = repo.run(&["rules", "approve", "PAY-002"]);
    assert_ok(&run);
    assert_eq!(run.stdout, "PAY-002 is now validated\n");
    assert_eq!(remote.rules()[1]["status"], json!("validated"));
    assert!(remote.requests().await.contains(&format!(
        "PUT /v1/tenants/{TENANT}/projects/{PROJECT}/rules/PAY-002"
    )));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_the_remote_refuses_says_why() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    assert_ok(&repo.run(&["rules", "add", "--title", "T", "--statement", "S."]));
    remote.with(|b| b.forbid_replace = Some("You may not approve Rules: ask Dana.".to_owned()));
    let run = repo.run(&["rules", "approve", "PAY-002"]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(
        run.stderr.contains("You may not approve Rules: ask Dana."),
        "{}",
        run.stderr
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_the_remote_does_not_implement_stops_with_exit_code_4() {
    let remote = FakeRemote::start().await;
    remote.with(|b| {
        b.not_implemented.insert("createRule");
    });
    let repo = RemoteRepo::new(&remote);
    let run = repo.run(&["rules", "add", "--title", "T", "--statement", "S."]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains("does not implement"), "{}", run.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn rules_format_has_no_rules_file_to_format() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    let run = repo.run(&["rules", "format"]);
    assert_eq!(run.code, 2, "{}", run.stderr);
    assert!(run.stderr.contains("[remote]"), "{}", run.stderr);
}

// --- Recipes -----------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_recipe_sends_candidates_and_warns_about_each_duplicate() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    repo.repo.write(
        "proposals.json",
        r#"{"proposals": [
            {"title": "Caps", "statement": "A discount is capped."},
            {"title": "Again", "statement": "A refund never exceeds the payment."}
        ]}"#,
    );
    let run = repo.run(&[
        "recipe",
        "exec",
        "file-import",
        "--answer",
        "path=proposals.json",
    ]);
    assert_ok(&run);
    assert_eq!(
        run.stdout,
        "Created PAY-002 (proposed): Caps\n1 created, 1 skipped\n"
    );
    assert_eq!(
        run.stderr,
        "rulelink: warning: skipped proposal 2 (Again): same statement as PAY-001\n"
    );
    assert_eq!(remote.rules().len(), 2);
    assert_eq!(repo.repo.read("rules/rules.json"), None);
}

// --- check and its results --------------------------------------------------------------------

fn git(repo: &RemoteRepo, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(repo.repo.path())
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn check_uses_the_remote_levels_and_sends_its_report_with_the_commit() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    repo.repo.write("src/a.rs", "// @rule PAY-404\n");
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    let sha = git(&repo, &["rev-parse", "HEAD"]);

    let run = repo.run(&["check", "--format", "json"]);
    let report: Value = serde_json::from_str(&run.stdout).expect("json report");
    // `orphan-rule` is off on the Remote: PAY-001 has no code but is not reported.
    let names: Vec<&str> = report["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["name"].as_str())
        .collect();
    assert_eq!(names, ["unknown-reference"], "{}", run.stdout);
    let results = remote.results();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["report"], report);
    assert_eq!(results[0]["commit"], json!(sha));
    assert_eq!(results[0]["uncommitted"], json!(false));

    repo.repo.write("src/b.rs", "// new file\n");
    let _ = repo.run(&["check"]);
    assert_eq!(remote.results()[1]["uncommitted"], json!(true));
}

#[tokio::test(flavor = "multi_thread")]
async fn outside_git_the_commit_is_null() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    assert_ok(&repo.run(&["check"]));
    assert_eq!(remote.results()[0]["commit"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_send_is_a_warning_that_keeps_the_exit_code() {
    let remote = FakeRemote::start().await;
    remote.with(|b| {
        b.not_implemented.insert("sendResult");
    });
    let repo = RemoteRepo::new(&remote);
    let run = repo.run(&["check"]);
    assert_ok(&run);
    assert!(
        run.stderr.starts_with("rulelink: warning: "),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("does not implement"), "{}", run.stderr);

    repo.repo.write("src/a.rs", "// @rule PAY-404\n");
    remote.with(|b| b.levels = json!({"unknown-reference": "error"}));
    let run = repo.run(&["check"]);
    assert_eq!(run.code, 1, "{}", run.stderr);
}

// --- Mismatches ------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_level_on_a_known_finding_stops_every_command() {
    let remote = FakeRemote::start().await;
    let state = json!({"rules": {"format": 1, "rules": []}, "levels": {"orphan-rule": "fatal"}});
    remote.with(|b| b.raw_state = Some(state));
    let repo = RemoteRepo::new(&remote);
    for args in [&["check"][..], &["rules", "list"], &["where", "PAY-001"]] {
        let run = repo.run(args);
        assert_eq!(run.code, 4, "{args:?}: {}", run.stderr);
        assert!(run.stderr.contains("orphan-rule"), "{}", run.stderr);
        assert!(run.stderr.contains("update Rulelink"), "{}", run.stderr);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_field_stops_the_command() {
    let remote = FakeRemote::start().await;
    remote.with(|b| b.raw_state = Some(json!({"rules": {"format": 1, "rules": []}})));
    let repo = RemoteRepo::new(&remote);
    let run = repo.run(&["rules", "list"]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains("levels"), "{}", run.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_keys_are_accepted_and_unknown_findings_are_warned_about() {
    let remote = FakeRemote::start().await;
    let state = json!({
        "rules": {"format": 1, "rules": []},
        "levels": {"future-finding": "error"},
        "next-feature": {"anything": true},
    });
    remote.with(|b| {
        b.raw_state = Some(state);
        b.discovery = json!({"contract": 1, "news": "ignored"});
    });
    let repo = RemoteRepo::new(&remote);
    let run = repo.run(&["rules", "list"]);
    assert_ok(&run);
    assert!(run.stderr.contains("rulelink: warning: "), "{}", run.stderr);
    assert!(run.stderr.contains("future-finding"), "{}", run.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_contract_stops_the_command() {
    let remote = FakeRemote::start().await;
    remote.with(|b| b.discovery = json!({"contract": 2}));
    let repo = RemoteRepo::new(&remote);
    let run = repo.run(&["rules", "list"]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains("contract"), "{}", run.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_credentials_the_error_says_how_to_authenticate() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    let run = repo.run_env(&["rules", "list"], &[]);
    assert_eq!(run.code, 4, "{}", run.stderr);
    for way in ["rulelink login", "SSH", "RULELINK_TOKEN"] {
        assert!(run.stderr.contains(way), "{way}: {}", run.stderr);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_is_sent_only_to_the_remote_and_named_with_verbose() {
    let remote = FakeRemote::start().await;
    let repo = RemoteRepo::new(&remote);
    let run = repo.run(&["rules", "list", "--verbose"]);
    assert_ok(&run);
    assert!(run.stderr.contains("RULELINK_TOKEN"), "{}", run.stderr);
    let auths = remote.authorizations().await;
    assert_ne!(auths, Vec::<String>::new());
    assert!(
        auths.iter().all(|a| *a == format!("Bearer {TOKEN}")),
        "{auths:?}"
    );
    // Discovery is never authenticated.
    let requests = remote.server.received_requests().await.unwrap_or_default();
    assert!(
        requests
            .iter()
            .filter(|r| r.url.path() == "/.well-known/rulelink")
            .all(|r| !r.headers.contains_key("authorization"))
    );
}

// --- Without a Remote ----------------------------------------------------------------------

#[test]
fn a_local_import_warns_about_each_skipped_duplicate() {
    let repo = rulelink_e2e::Repo::new();
    assert_eq!(repo.run(&["init"]).code, 0);
    assert_eq!(
        repo.run(&["rules", "add", "--title", "T", "--statement", "Same."])
            .code,
        0
    );
    repo.write(
        "p.json",
        r#"{"proposals": [{"title": "Again", "statement": "same."}]}"#,
    );
    let run = repo.run(&["recipe", "exec", "file-import", "--answer", "path=p.json"]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "0 created, 1 skipped\n");
    assert_eq!(
        run.stderr,
        "rulelink: warning: skipped proposal 1 (Again): same statement as RULE-001\n"
    );
}
