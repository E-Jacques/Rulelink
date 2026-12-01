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
    let mut problems = Vec::new();
    // Reference files by their path inside a skill, with the skill folder they come from.
    let mut shared: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let folders = match skill_folders(root) {
        Ok(folders) => folders,
        Err(problem) => return vec![problem],
    };
    for skill in folders {
        let name = skill
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        check_front_matter(&name, &skill.join("SKILL.md"), &mut problems);
        let mut files = Vec::new();
        collect_markdown(&skill, &mut files);
        for file in files {
            let shown = relative(root, &file);
            let text = match fs::read_to_string(&file) {
                Ok(text) => text,
                Err(e) => {
                    problems.push(format!("{shown}: cannot read it as UTF-8 text: {e}"));
                    continue;
                }
            };
            check_text(&shown, &text, commands, codes, &mut problems);
            docs::check_links(root, &file, &mut problems);
            check_links_stay_inside(&shown, &skill, &file, &text, &mut problems);
            let inside = relative(&skill, &file);
            if inside != "SKILL.md" {
                shared.entry(inside).or_default().push((name.clone(), text));
            }
        }
    }
    check_shared_copies(shared, &mut problems);
    problems
}

/// A reference file at the same path in several skills must be the same text in each.
fn check_shared_copies(
    shared: BTreeMap<String, Vec<(String, String)>>,
    problems: &mut Vec<String>,
) {
    for (path, copies) in shared {
        if copies.windows(2).any(|pair| pair[0].1 != pair[1].1) {
            let skills: Vec<&str> = copies.iter().map(|(skill, _)| skill.as_str()).collect();
            problems.push(format!(
                "{path} differs between skills {}: keep every copy identical",
                skills.join(", ")
            ));
        }
    }
}

/// The Finding codes (`RL001`) a page lists, in order, each once.
fn finding_codes(text: &str) -> Vec<String> {
    let mut codes: Vec<String> = Vec::new();
    for code in code_tokens(text) {
        if !codes.iter().any(|known| known == code) {
            codes.push(code.to_string());
        }
    }
    codes
}

/// The words of `text` that are a Finding code: `RL` then exactly three digits.
fn code_tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| {
            word.len() == 5
                && word.starts_with("RL")
                && word[2..].chars().all(|c| c.is_ascii_digit())
        })
}

/// The skill folders under `root`. A missing or unreadable `root` is a problem: a lint that
/// finds no skill must not pass.
fn skill_folders(root: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(root)
        .map_err(|e| format!("cannot read the skills folder {}: {e}", root.display()))?;
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    Ok(folders)
}

fn collect_markdown(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_markdown(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
}

/// `path` relative to `base`, `/`-separated, for messages and for matching shared copies.
fn relative(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// `SKILL.md` starts with a front matter block naming the skill after its folder, with a
/// non-empty description. Only the block between the first two `---` lines counts.
fn check_front_matter(name: &str, skill: &Path, problems: &mut Vec<String>) {
    let Ok(text) = fs::read_to_string(skill) else {
        problems.push(format!("{name}: missing SKILL.md"));
        return;
    };
    let text = text.replace("\r\n", "\n");
    let Some(block) = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---").map(|(block, _)| block))
    else {
        problems.push(format!("{name}: missing front matter"));
        return;
    };
    let field = |key: &str| {
        block
            .lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
            .map(str::trim)
    };
    if field("name") != Some(name) {
        problems.push(format!(
            "{name}: front matter `name` must equal the folder name"
        ));
    }
    if field("description").is_none_or(str::is_empty) {
        problems.push(format!(
            "{name}: front matter `description` is missing or empty"
        ));
    }
}

/// Checks the `rulelink` invocations and the Finding codes of one file.
fn check_text(
    shown: &str,
    text: &str,
    commands: &[Command],
    codes: &[String],
    problems: &mut Vec<String>,
) {
    for invocation in invocations(text) {
        if let Some(problem) = check_invocation(&invocation, commands) {
            problems.push(format!("{shown}: {problem}"));
        }
    }
    let mut reported: Vec<&str> = Vec::new();
    for code in code_tokens(text) {
        if !codes.iter().any(|known| known == code) && !reported.contains(&code) {
            reported.push(code);
            problems.push(format!(
                "{shown}: `{code}` is not a Finding of the public Findings page"
            ));
        }
    }
}

/// The `rulelink …` command lines of a Markdown text: inline code spans outside fenced blocks,
/// and the lines of fenced blocks. Each is returned as the words after `rulelink`.
fn invocations(text: &str) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        let spans: Vec<&str> = if in_fence {
            vec![line.trim().trim_start_matches("$ ")]
        } else {
            line.split('`').skip(1).step_by(2).collect()
        };
        // A shell line may chain commands: each one is checked on its own.
        for command in spans.iter().flat_map(|span| span.split(['&', '|', ';'])) {
            let mut words = command.split_whitespace();
            if words.next() == Some("rulelink") {
                found.push(words.map(str::to_string).collect());
            }
        }
    }
    found
}

/// Why `rulelink <words>` is not something the binary accepts, if it is not.
fn check_invocation(words: &[String], commands: &[Command]) -> Option<String> {
    let typed = format!("rulelink {}", words.join(" "));
    // `rulelink` alone names the tool in prose; it is not an invocation.
    if matches!(
        words.first().map(String::as_str),
        None | Some("--version" | "-V" | "--help" | "-h")
    ) {
        return None;
    }
    let Some(command) = commands
        .iter()
        .filter(|command| words.starts_with(&command.path))
        .max_by_key(|command| command.path.len())
    else {
        return Some(format!("`{typed}` is not a command of the CLI"));
    };
    for word in &words[command.path.len()..] {
        let option = word.split('=').next().unwrap_or(word);
        if option.starts_with("--")
            && option != "--help"
            && !command.options.iter().any(|known| known == option)
        {
            return Some(format!(
                "`{typed}`: `rulelink {}` has no option `{option}`",
                command.path.join(" ")
            ));
        }
    }
    None
}

/// A skill is installed on its own, so a relative link must stay inside its folder.
fn check_links_stay_inside(
    shown: &str,
    skill: &Path,
    file: &Path,
    text: &str,
    problems: &mut Vec<String>,
) {
    let base = relative(skill, file.parent().unwrap_or(skill));
    for target in text.lines().flat_map(docs::link_targets) {
        if target.contains("://") || target.starts_with("mailto:") || target.starts_with('#') {
            continue;
        }
        let path = target.split('#').next().unwrap_or(target);
        let mut depth: usize = base.split('/').filter(|part| !part.is_empty()).count();
        let mut leaves = path.starts_with('/');
        for part in path.split('/') {
            match part {
                ".." => match depth.checked_sub(1) {
                    Some(up) => depth = up,
                    None => leaves = true,
                },
                "" | "." => {}
                _ => depth += 1,
            }
        }
        if leaves {
            problems.push(format!(
                "{shown}: link to `{target}` leaves the skill folder, which is installed on its own"
            ));
        }
    }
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
    fn the_tool_name_alone_passes() {
        let found = problems_of("name", "Read Rules only through `rulelink`.\n");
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
        assert!(
            found.iter().any(|m| m.contains("front matter")),
            "{found:?}"
        );
    }

    #[test]
    fn a_missing_skills_folder_fails() {
        let root = std::env::temp_dir().join(format!("xtask-skills-{}-none", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let found = check(&root, &commands(), &codes());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("cannot read"), "{found:?}");
    }

    #[test]
    fn a_file_that_is_not_utf8_fails() {
        let root = tree("utf8", &[("demo/SKILL.md", SKILL)]);
        fs::write(root.join("demo/notes.md"), [0xff, 0xfe, b'a']).expect("write the file");
        let found = check(&root, &commands(), &codes());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("demo/notes.md"), "{found:?}");
    }

    #[test]
    fn a_link_leaving_the_skill_fails() {
        let other = SKILL.replace("demo", "other");
        let root = tree(
            "leave",
            &[
                (
                    "demo/SKILL.md",
                    &format!("{SKILL}See [it](../other/SKILL.md).\n"),
                ),
                ("other/SKILL.md", &other),
            ],
        );
        let found = check(&root, &commands(), &codes());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("leaves the skill"), "{found:?}");
    }

    #[test]
    fn chained_commands_are_each_checked() {
        let body = "```bash\nrulelink import file p.json && rulelink check --format json\ncd app && rulelink check --changed\n```\n";
        let found = problems_of("chain", body);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("--changed"), "{found:?}");
    }

    #[test]
    fn the_name_must_be_in_the_front_matter() {
        let text = "---\nname: wrong\ndescription: Use it.\n---\n\nname: demo\n";
        let root = tree("fmname", &[("demo/SKILL.md", text)]);
        let found = check(&root, &commands(), &codes());
        assert!(found.iter().any(|m| m.contains("`name`")), "{found:?}");
    }

    #[test]
    fn an_empty_description_fails() {
        let root = tree(
            "emptydesc",
            &[("demo/SKILL.md", "---\nname: demo\ndescription:\n---\n")],
        );
        let found = check(&root, &commands(), &codes());
        assert!(found.iter().any(|m| m.contains("description")), "{found:?}");
    }

    #[test]
    fn the_findings_page_gives_its_codes() {
        let page = "| `RL001` | `unknown-reference` |\n| `RL106` | `not-canonical` |\nSee RL1000 nowhere.\n";
        assert_eq!(
            finding_codes(page),
            vec!["RL001".to_string(), "RL106".to_string()]
        );
    }
}
