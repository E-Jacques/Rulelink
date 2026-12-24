//! What the editor shows of a Rule. Its text may come from Jira or a Remote: it is shown as it
//! is written, and never read as Markdown.

use async_lsp::lsp_types::{MarkupContent, MarkupKind};
use rulelink_app::{Rule, RuleId, RuleSet};

/// Longest title in a hint, in characters.
const HINT_LENGTH: usize = 40;

/// Ends a title that was shortened.
const ELLIPSIS: char = '…';

/// The title of a Rule on one line, shortened to fit beside the code.
pub fn hint(rule: &Rule) -> String {
    let title = one_line(&rule.title);
    if title.chars().count() <= HINT_LENGTH {
        return title;
    }
    let mut short: String = title.chars().take(HINT_LENGTH - 1).collect();
    short.truncate(short.trim_end().len());
    short.push(ELLIPSIS);
    short
}

/// The text of the Rule that has the Identifier `id`, or why there is none.
pub fn hover(rules: &RuleSet, id: &RuleId, kind: MarkupKind) -> MarkupContent {
    let paragraphs = match rules.find(id) {
        Ok(Some(rule)) => rule_paragraphs(rules, rule),
        Ok(None) => vec![format!("{id} is not a Rule of this project")],
        Err(shared) => vec![shared.to_string()],
    };
    let written: Vec<_> = paragraphs
        .iter()
        .map(|paragraph| written(paragraph, &kind))
        .collect();
    MarkupContent {
        kind,
        value: written.join("\n\n"),
    }
}

fn rule_paragraphs(rules: &RuleSet, rule: &Rule) -> Vec<String> {
    let mut paragraphs = vec![
        format!("{}: {}", rule.id, one_line(&rule.title)),
        format!("Status: {}", rule.status),
        rule.statement.clone(),
    ];
    if let Some(scope) = &rule.scope {
        for (label, cases) in [("Covered", &scope.covered), ("Excluded", &scope.excluded)] {
            if !cases.is_empty() {
                paragraphs.push(format!("{label}: {}", cases.join(", ")));
            }
        }
    }
    if let Some(id) = &rule.superseded_by {
        let title = match rules.find(id) {
            Ok(Some(successor)) => format!(": {}", one_line(&successor.title)),
            _ => String::new(),
        };
        paragraphs.push(format!("Superseded by {id}{title}"));
    }
    paragraphs
}

/// A paragraph that shows `text` as it is, but for blank lines and the spaces around lines:
/// Markdown would make code of an indented line.
fn written(text: &str, kind: &MarkupKind) -> String {
    let lines = text
        .split(['\n', '\r'])
        .map(one_line)
        .filter(|line| !line.is_empty());
    match kind {
        MarkupKind::PlainText => lines.collect::<Vec<_>>().join("\n"),
        // Two spaces at the end of a line keep the line break.
        MarkupKind::Markdown => lines
            .map(|line| escaped(&line))
            .collect::<Vec<_>>()
            .join("  \n"),
    }
}

/// `text` with every run of whitespace as one space, and any other control character escaped.
fn one_line(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    let mut line = String::with_capacity(text.len());
    for c in words.join(" ").chars() {
        if c.is_control() {
            line.extend(c.escape_default());
        } else {
            line.push(c);
        }
    }
    line
}

/// `text` with a backslash before each ASCII punctuation character: Markdown then takes it
/// as itself, whatever it would have meant.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use rulelink_app::RuleStatus;

    use super::*;

    fn rule(title: &str, statement: &str) -> Rule {
        Rule {
            id: RuleId("RULE-1".to_owned()),
            title: title.to_owned(),
            statement: statement.to_owned(),
            status: RuleStatus::Validated,
            applications: Vec::new(),
            module: None,
            scope: None,
            origin: None,
            related: Vec::new(),
            superseded_by: None,
        }
    }

    fn shown(statement: &str, kind: MarkupKind) -> String {
        let mut rules = RuleSet::empty();
        rules.rules.push(rule("T", statement));
        hover(&rules, &RuleId("RULE-1".to_owned()), kind).value
    }

    #[test]
    fn markdown_in_a_statement_is_escaped() {
        let hostile = "[a](command:x) ![b](http://c) <img src=d> `e` &lt; https://f www.g.h $(i)";
        let value = shown(hostile, MarkupKind::Markdown);
        let expected = r"\[a\]\(command\:x\) \!\[b\]\(http\:\/\/c\) \<img src\=d\> \`e\` \&lt\; https\:\/\/f www\.g\.h \$\(i\)";
        assert!(value.ends_with(expected), "{value}");
        assert!(shown(hostile, MarkupKind::PlainText).ends_with(hostile));
    }

    #[test]
    fn lines_are_kept_and_none_can_become_code_a_list_or_a_title() {
        let value = shown("a\r\n\n    b\n\t- c\n# d\n===", MarkupKind::Markdown);
        let expected = "\n\na  \nb  \n\\- c  \n\\# d  \n\\=\\=\\=";
        assert!(value.ends_with(expected), "{value:?}");
    }

    #[test]
    fn control_characters_are_escaped() {
        let value = shown("a\u{1b}[31m", MarkupKind::PlainText);
        assert!(value.ends_with("a\\u{1b}[31m"), "{value:?}");
    }

    #[test]
    fn a_hint_is_one_short_line() {
        assert_eq!(hint(&rule("a\nb  c", "S")), "a b c");
        let exact = "é".repeat(HINT_LENGTH);
        assert_eq!(hint(&rule(&exact, "S")), exact);
        let long = format!("{} {}", "é".repeat(HINT_LENGTH - 2), "f".repeat(9));
        let short = format!("{}…", "é".repeat(HINT_LENGTH - 2));
        assert_eq!(hint(&rule(&long, "S")), short);
    }
}
