//! `skills-lint`: the skills of `skills/` must load in an agent and match the real CLI.
//!
//! Each `skills/<name>/SKILL.md` declares `name` (the folder name) and `description` in its
//! front matter. Every Markdown file of a skill may only use commands and options the binary
//! reports, Finding codes the public documentation lists and links that resolve. A reference
//! file shared by several skills is the same text in each.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::docs::{self, Command};

/// Runs the lint on `skills/` against the commands of the real binary and the Finding codes of
/// `docs/public/concepts/findings.md`.
pub fn run() -> Result<(), String> {
    let commands = docs::discover_commands()?;
    let findings = fs::read_to_string("docs/public/concepts/findings.md")
        .map_err(|e| format!("cannot read the Findings page: {e}"))?;
    let problems = check(Path::new("skills"), &commands, &finding_codes(&findings));
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

/// Returns one message per problem found in the skills under `root`.
pub fn check(root: &Path, commands: &[Command], codes: &[String]) -> Vec<String> {
    let _ = (root, commands, codes);
    Vec::new()
}

/// The Finding codes (`RL001`) a page lists.
fn finding_codes(text: &str) -> Vec<String> {
    let _ = text;
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = "---\nname: demo\ndescription: Use when testing.\n---\n\n# demo\n";

    fn commands() -> Vec<Command> {
        let leaf = |path: &[&str], options: &[&str]| Command {
            path: path.iter().map(|w| (*w).to_string()).collect(),
            options: options.iter().map(|o| (*o).to_string()).collect(),
        };
        vec![
            leaf(&["check"], &["--format"]),
            leaf(&["context"], &["--format"]),
            leaf(&["where"], &[]),
            leaf(&["rules", "approve"], &[]),
            leaf(&["rules", "list"], &["--status"]),
            leaf(&["import", "file"], &["--dry-run"]),
        ]
    }

    fn codes() -> Vec<String> {
        vec!["RL001".into(), "RL005".into()]
    }

    /// Builds a `skills/` tree in a fresh temporary folder.
    fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("xtask-skills-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (path, text) in files {
            let file = root.join(path);
            fs::create_dir_all(file.parent().expect("a parent folder")).expect("create the folder");
            fs::write(file, text).expect("write the file");
        }
        root
    }

    /// The problems of one skill `demo` whose `SKILL.md` ends with `body`.
    fn problems_of(name: &str, body: &str) -> Vec<String> {
        let root = tree(name, &[("demo/SKILL.md", &format!("{SKILL}{body}"))]);
        check(&root, &commands(), &codes())
    }

    #[test]
    fn real_commands_and_options_pass() {
        let body = "Run `rulelink context src/a.rs --format json`, then `rulelink where RULE-1`.\n\n```bash\nrulelink import file rulelink-proposals.json --dry-run\nrulelink --version\n```\n\nCite `RL005` if needed.\n";
        let found = problems_of("ok", body);
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn an_unknown_command_fails() {
        let found = problems_of("cmd", "Then run `rulelink annotate src/a.rs:3 RULE-1`.\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("demo/SKILL.md") && found[0].contains("rulelink annotate"));
    }

    #[test]
    fn a_group_without_its_subcommand_fails() {
        let found = problems_of("group", "```bash\nrulelink rules show RULE-1\n```\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("rulelink rules show"), "{found:?}");
    }

    #[test]
    fn an_unknown_option_fails() {
        let found = problems_of("opt", "Run `rulelink check --changed --format json`.\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("--changed") && found[0].contains("rulelink check"));
    }

    #[test]
    fn an_option_written_with_its_value_is_known() {
        let found = problems_of("eq", "Run `rulelink check --format=json`.\n");
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn an_unknown_finding_code_fails() {
        let found = problems_of("code", "A malformed tag gives `RL006`.\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("RL006"), "{found:?}");
    }

    #[test]
    fn a_broken_link_fails() {
        let found = problems_of("link", "See [statuses](reference/statuses.md).\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("reference/statuses.md"), "{found:?}");
    }

    #[test]
    fn a_reference_file_is_checked_too() {
        let root = tree(
            "ref",
            &[
                ("demo/SKILL.md", SKILL),
                ("demo/reference/a.md", "Use `rulelink annotate`.\n"),
            ],
        );
        let found = check(&root, &commands(), &codes());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("demo/reference/a.md"), "{found:?}");
    }

    #[test]
    fn a_shared_reference_file_differs_fails() {
        let other = SKILL.replace("demo", "other");
        let root = tree(
            "shared",
            &[
                ("demo/SKILL.md", SKILL),
                ("demo/reference/annotation.md", "One text.\n"),
                ("other/SKILL.md", &other),
                ("other/reference/annotation.md", "Another text.\n"),
            ],
        );
        let found = check(&root, &commands(), &codes());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("reference/annotation.md"), "{found:?}");
    }

    #[test]
    fn the_front_matter_is_still_checked() {
        let root = tree("front", &[("demo/SKILL.md", "# demo\n")]);
        let found = check(&root, &commands(), &codes());
        assert!(found.iter().any(|m| m.contains("front matter")), "{found:?}");
    }

    #[test]
    fn the_findings_page_gives_its_codes() {
        let page = "| `RL001` | `unknown-reference` |\n| `RL106` | `not-canonical` |\nSee RL1000 nowhere.\n";
        assert_eq!(finding_codes(page), vec!["RL001".to_string(), "RL106".to_string()]);
    }
}
