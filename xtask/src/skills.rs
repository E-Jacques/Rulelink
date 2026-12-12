//! `skills-lint`: the skills of `skills/` must load in an agent and match the real CLI.
//!
//! Each `skills/<name>/SKILL.md` declares `name` (the folder name) and `description` in its
//! front matter. Every Markdown file of a skill may only use commands and options the binary
//! reports, Finding codes the public documentation lists and links that resolve. A reference
//! file shared by several skills is the same text in each.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::docs::{self, Command};

/// Runs the lint on `skills/` against the commands of the real binary and the Finding codes of
/// `docs/public/concepts/findings.md`. With `write`, first regenerates every
/// `reference/check-report.md` from the public pages.
pub fn run(write: bool) -> Result<(), String> {
    let read =
        |path: &str| fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"));
    let findings = read("docs/public/concepts/findings.md")?;
    let report = check_report(&findings, &read("docs/public/cli/check.md")?)?;
    let root = Path::new("skills");
    if write {
        write_reports(root, &report)?;
    }
    let commands = docs::discover_commands()?;
    let mut problems = check(root, &commands, &finding_codes(&findings));
    problems.extend(check_reports(root, &report));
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

/// Where `reference/check-report.md` comes from, said at its top and in problem messages.
const REPORT_SOURCES: &str = "docs/public/concepts/findings.md and docs/public/cli/check.md";

/// The tables a check report copies: page, section, and the columns kept, by header name.
const REPORT_TABLES: [(&str, &str, &[&str]); 4] = [
    (
        "findings.md",
        "Findings about your code",
        &["Code", "Name", "What it means", "Default level"],
    ),
    (
        "findings.md",
        "Findings about the rules file",
        &["Code", "Name", "What it means", "Default level"],
    ),
    ("check.md", "JSON report", &["field", "value"]),
    ("check.md", "Exit codes", &["code", "meaning"]),
];

/// The text of every `reference/check-report.md`, copied from the public pages that own each
/// fact: the Findings page (codes, names, meanings, levels) and the `check` page (JSON fields,
/// exit codes). A missing section, column or row is an error, never an empty or shifted table.
fn check_report(findings_page: &str, check_page: &str) -> Result<String, String> {
    let mut report = format!(
        "<!-- Generated from {REPORT_SOURCES} by `cargo xtask skills-lint --write`. Do not edit. -->\n\n\
         # `rulelink check --format json`\n"
    );
    for (page, heading, columns) in REPORT_TABLES {
        let text = if page == "findings.md" {
            findings_page
        } else {
            check_page
        };
        let rows = table_columns(page, heading, &section(page, text, heading)?, columns)?;
        let _ = write!(report, "\n## {heading}\n\n| {} |\n|", columns.join(" | "));
        report.push_str(&" --- |".repeat(columns.len()));
        report.push('\n');
        for row in rows {
            report.push_str(&without_link_targets(&format!("| {} |\n", row.join(" | "))));
        }
    }
    Ok(report)
}

/// The text under the `## <heading>` of `page`, up to the next `## ` heading.
fn section(page: &str, text: &str, heading: &str) -> Result<String, String> {
    let needle = format!("\n## {heading}\n");
    let start = text
        .find(&needle)
        .ok_or_else(|| format!("no `## {heading}` section on {page}"))?;
    let body = &text[start + needle.len()..];
    Ok(body[..body.find("\n## ").unwrap_or(body.len())].to_string())
}

/// The body rows of the first table of a section, keeping only `columns`, found by header.
fn table_columns(
    page: &str,
    heading: &str,
    section: &str,
    columns: &[&str],
) -> Result<Vec<Vec<String>>, String> {
    let at = |problem: String| format!("{page}, `## {heading}`: {problem}");
    let mut lines = section
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'));
    let header = cells(lines.next().ok_or_else(|| at("no table".into()))?);
    let indexes = columns
        .iter()
        .map(|column| {
            header
                .iter()
                .position(|name| name == column)
                .ok_or_else(|| at(format!("no `{column}` column")))
        })
        .collect::<Result<Vec<usize>, String>>()?;
    let rows: Vec<Vec<String>> = lines
        .skip(1) // the `| --- |` line under the header
        .map(cells)
        .map(|row| {
            indexes
                .iter()
                .map(|&i| row.get(i).cloned().unwrap_or_default())
                .collect()
        })
        .collect();
    if rows.is_empty() {
        return Err(at("the table has no row".into()));
    }
    Ok(rows)
}

/// The trimmed cells of a Markdown table line. A `|` inside a code span stays in its cell.
fn cells(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut in_code = false;
    for c in line
        .trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .chars()
    {
        match c {
            '`' => {
                in_code = !in_code;
                cell.push(c);
            }
            '|' if !in_code => cells.push(std::mem::take(&mut cell).trim().to_string()),
            _ => cell.push(c),
        }
    }
    cells.push(cell.trim().to_string());
    cells
}

/// `text` with each Markdown link `[label](target)` replaced by its label: a link of a public
/// page does not resolve once copied into a skill.
fn without_link_targets(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    // Find `](` first, then the `[` nearest before it: a `[` earlier on the line, as in
    // `findings[]`, is not the start of the label.
    while let Some(close) = rest.find("](") {
        let Some(open) = rest[..close].rfind('[') else {
            break;
        };
        let Some(end) = rest[close..].find(')').map(|i| close + i) else {
            break;
        };
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..close]);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// One problem per skill whose `reference/check-report.md` cannot be read or is not `expected`.
fn check_reports(root: &Path, expected: &str) -> Vec<String> {
    let Ok(folders) = skill_folders(root) else {
        return Vec::new(); // `check` already reports an unreadable root.
    };
    let mut problems = Vec::new();
    for report in folders
        .iter()
        .map(|skill| skill.join("reference/check-report.md"))
    {
        if !report.exists() {
            continue;
        }
        let shown = relative(root, &report);
        match fs::read_to_string(&report) {
            Err(e) => problems.push(format!("{shown}: cannot read it: {e}")),
            Ok(text) if text != expected => problems.push(format!(
                "{shown} is out of date with {REPORT_SOURCES}: run `cargo xtask skills-lint --write`"
            )),
            Ok(_) => {}
        }
    }
    problems
}

/// Rewrites the `reference/check-report.md` of every skill that has one. Each file is written to
/// a temporary file first, then renamed, so a failure never leaves a half-written report.
fn write_reports(root: &Path, expected: &str) -> Result<(), String> {
    for skill in skill_folders(root)? {
        let report = skill.join("reference/check-report.md");
        if report.exists() {
            let temporary = report.with_extension("md.tmp");
            fs::write(&temporary, expected)
                .and_then(|()| fs::rename(&temporary, &report))
                .map_err(|e| format!("cannot write {}: {e}", report.display()))?;
        }
    }
    Ok(())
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
            leaf(&["recipe", "exec"], &["--answer"]),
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
        let body = "Run `rulelink context src/a.rs --format json`, then `rulelink where RULE-1`.\n\n```bash\nrulelink recipe exec file-import --answer path=rulelink-proposals.json\nrulelink --version\n```\n\nCite `RL005` if needed.\n";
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
        let body = "```bash\nrulelink recipe exec file-import --answer path=p.json && rulelink check --format json\ncd app && rulelink check --changed\n```\n";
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

    const FINDINGS: &str = "# Findings\n\n## Findings about your code\n\n| Code | Name | What it means | Default level |\n| --- | --- | --- | --- |\n| `RL001` | `unknown-reference` | The code cites an unknown Identifier. | `error` |\n\nText.\n\n## Findings about the rules file\n\n| Code | Name | What it means | Default level | How to fix it |\n| --- | --- | --- | --- | --- |\n| `RL106` | `not-canonical` | Not canonical. | `warning` | Run format. |\n\n## Change a level\n\n| `off` | hides it |\n";
    const CHECK: &str = "# check\n\n## JSON report\n\n| field | value |\n| --- | --- |\n| `schema` | The version. |\n\n## Exit codes\n\n| code | meaning |\n| --- | --- |\n| `0` | No error. |\n| `1` | Errors. |\n\n## See also\n";

    fn report_of(findings: &str, check: &str) -> String {
        check_report(findings, check).expect("both pages have their tables")
    }

    #[test]
    fn the_report_lists_every_finding_field_and_exit_code() {
        let report = report_of(FINDINGS, CHECK);
        for row in [
            "| `RL001` | `unknown-reference` | The code cites an unknown Identifier. | `error` |",
            "| `RL106` | `not-canonical` | Not canonical. | `warning` |",
            "| `schema` | The version. |",
            "| `1` | Errors. |",
        ] {
            assert!(report.contains(row), "missing {row} in:\n{report}");
        }
        assert!(
            report.contains("cargo xtask skills-lint --write"),
            "{report}"
        );
    }

    #[test]
    fn a_table_outside_the_read_sections_is_ignored() {
        let report = report_of(FINDINGS, CHECK);
        assert!(!report.contains("`off`"), "{report}");
    }

    #[test]
    fn columns_are_taken_by_their_header() {
        let findings = FINDINGS.replace(
            "| Code | Name | What it means | Default level |\n| --- | --- | --- | --- |\n| `RL001` | `unknown-reference` | The code cites an unknown Identifier. | `error` |",
            "| Code | Name | What it means | Since | Default level |\n| --- | --- | --- | --- | --- |\n| `RL001` | `unknown-reference` | The code cites an unknown Identifier. | 0.1.0 | `error` |",
        );
        let report = report_of(&findings, CHECK);
        assert!(
            report.contains("| `RL001` | `unknown-reference` | The code cites an unknown Identifier. | `error` |"),
            "{report}"
        );
    }

    #[test]
    fn a_renamed_column_fails() {
        let findings = FINDINGS.replacen("Default level", "Level", 1);
        let error = check_report(&findings, CHECK).expect_err("a column is missing");
        assert!(
            error.contains("Default level") && error.contains("findings.md"),
            "{error}"
        );
    }

    #[test]
    fn an_empty_table_fails() {
        let check = CHECK.replace("| `0` | No error. |\n| `1` | Errors. |\n", "");
        let error = check_report(FINDINGS, &check).expect_err("no exit code row");
        assert!(error.contains("Exit codes"), "{error}");
    }

    #[test]
    fn the_report_needs_the_exit_codes_section() {
        let check = CHECK.replace("## Exit codes", "## Codes");
        let error = check_report(FINDINGS, &check).expect_err("no exit code section");
        assert!(
            error.contains("Exit codes") && error.contains("check.md"),
            "{error}"
        );
    }

    #[test]
    fn a_bar_inside_code_stays_in_its_cell() {
        let check = CHECK.replace(
            "| `schema` | The version. |",
            "| `format` | `human | json`. |",
        );
        let report = report_of(FINDINGS, &check);
        assert!(
            report.contains("| `format` | `human | json`. |"),
            "{report}"
        );
    }

    #[test]
    fn the_report_keeps_link_text_without_its_target() {
        let findings = FINDINGS.replace(
            "The code cites an unknown Identifier.",
            "See [the grammar](rule-format.md#identifier).",
        );
        let report = report_of(&findings, CHECK);
        assert!(report.contains("See the grammar."), "{report}");
        assert!(!report.contains("rule-format.md"), "{report}");
    }

    #[test]
    fn a_bracket_in_code_is_not_a_link() {
        let text = "`findings[].name` | Its name, as used to [change its level](../x.md#a).";
        assert_eq!(
            without_link_targets(text),
            "`findings[].name` | Its name, as used to change its level."
        );
    }

    #[test]
    fn an_out_of_date_report_fails_until_rewritten() {
        let root = tree(
            "report",
            &[
                ("demo/SKILL.md", SKILL),
                ("demo/reference/check-report.md", "old\n"),
            ],
        );
        let found = check_reports(&root, "new\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("demo/reference/check-report.md") && found[0].contains("--write")
        );
        write_reports(&root, "new\n").expect("write the report");
        let after = check_reports(&root, "new\n");
        assert!(after.is_empty(), "{after:?}");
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
