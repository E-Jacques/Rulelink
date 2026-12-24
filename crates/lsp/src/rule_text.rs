//! What the editor shows of a Rule. Its text may come from Jira or a Remote: it is shown as it
//! is written, and never read as Markdown.

use async_lsp::lsp_types::{MarkupContent, MarkupKind};
use rulelink_app::{Rule, RuleId, RuleSet};

use crate::visible::visible;

/// Longest title in a hint, in characters.
const HINT_LENGTH: usize = 40;

/// Ends a title that was shortened.
const ELLIPSIS: char = '…';

/// The title of a Rule on one line, shortened to fit beside the code. `None` if it is blank:
/// `check` reports it.
pub fn hint(rule: &Rule) -> Option<String> {
    let title = one_line(&rule.title);
    if title.is_empty() {
        return None;
    }
    if title.chars().count() <= HINT_LENGTH {
        return Some(title);
    }
    let mut short: String = title.chars().take(HINT_LENGTH - 1).collect();
    short.truncate(short.trim_end().len());
    short.push(ELLIPSIS);
    Some(short)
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

/// `text` with every run of whitespace as one space, and nothing that acts on the display.
fn one_line(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    visible(&words.join(" "))
}

/// One line that Markdown shows as it is. Only what would mean something where it stands gets
/// a backslash: some editors, such as Neovim, show the backslashes.
fn escaped(line: &str) -> String {
    let marker = line_marker(line);
    let mut out = String::with_capacity(line.len());
    for (at, c) in line.char_indices() {
        if marker == Some(at) || means_something(c, &line[..at], &line[at + c.len_utf8()..]) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Where the character is that makes a title, a list, a quote, a definition or a rule of the
/// whole line.
fn line_marker(line: &str) -> Option<usize> {
    let after_number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let number = line.len() - after_number.len();
    match line.chars().next()? {
        '#' | '>' | '-' | '+' | '=' | ':' => Some(0),
        _ if number > 0 && after_number.starts_with(['.', ')']) => Some(number),
        _ => None,
    }
}

/// Whether Markdown, or its GitHub extensions, could read `c` as something else than itself,
/// between the text `before` and `after` it on its line.
fn means_something(c: char, before: &str, after: &str) -> bool {
    let next = after.chars().next();
    let last = before.chars().next_back();
    let in_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    match c {
        // Escapes, code, emphasis, links and images, strikethrough, tables, addresses,
        // formulas, superscripts and the icons of VS Code.
        '\\' | '`' | '*' | '[' | ']' | '~' | '|' | '@' | '$' | '^' => true,
        // Emphasis, but not inside a word: `PRICING_V2`.
        '_' => !(in_word(last) && in_word(next)),
        // A tag or a comment, not `a < b`.
        '<' => next.is_some_and(|c| c.is_ascii_alphabetic() || "/!?".contains(c)),
        // `&lt;`, `&#60;`.
        '&' => next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '#'),
        // A bare address becomes a link.
        ':' => after.starts_with("//"),
        '.' => before
            .get(before.len().saturating_sub(3)..)
            .is_some_and(|word| word.eq_ignore_ascii_case("www")),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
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
        let hostile = "[a](command:x) ![b](http://c) <img src=d> `e` &lt; https://f WWW.g.h i@j.k";
        let value = shown(hostile, MarkupKind::Markdown);
        let expected = r"\[a\](command:x) !\[b\](http\://c) \<img src=d> \`e\` \&lt; https\://f WWW\.g.h i\@j.k";
        assert!(value.ends_with(expected), "{value}");
        assert!(shown(hostile, MarkupKind::PlainText).ends_with(hostile));
    }

    #[test]
    fn ordinary_punctuation_is_left_alone() {
        let text = "RULE-1 (PRICING_V2): 5 < 6, R & D; \"50 %\", 1.5 + 2 = 3.5 - why?";
        let value = shown(text, MarkupKind::Markdown);
        assert_eq!(value, format!("RULE-1: T\n\nStatus: validated\n\n{text}"));
    }

    #[test]
    fn lines_are_kept_and_none_can_become_code_a_list_or_a_title() {
        let value = shown("a\r\n\n    b\n\t- c\n# d\n12. e\n===", MarkupKind::Markdown);
        let expected = "\n\na  \nb  \n\\- c  \n\\# d  \n12\\. e  \n\\===";
        assert!(value.ends_with(expected), "{value:?}");
    }

    /// What a reader sees of `markdown`; panics if it is more than lines of text.
    fn read(markdown: &str) -> String {
        // Typographic quotes and dashes change how a text looks, not what it does.
        let options = Options::all() - Options::ENABLE_SMART_PUNCTUATION;
        Parser::new_ext(markdown, options)
            .map(|event| match event {
                Event::Text(text) => text.to_string(),
                Event::HardBreak => "\n".to_owned(),
                Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => String::new(),
                other => panic!("{other:?} in {markdown:?}"),
            })
            .collect()
    }

    proptest! {
        #[test]
        fn a_markdown_reader_sees_the_text_and_nothing_else(
            text in r"([-+*_=#>~`|<\[\]()!&;:.\\/^{}$ \n19a@é]|&lt;|<b>|<!--|\]\(|\[\^1\]:|:-|\$\$|---|```){0,20}",
        ) {
            let plain = written(&text, &MarkupKind::PlainText);
            let markdown = written(&text, &MarkupKind::Markdown);
            prop_assert_eq!(read(&markdown), plain, "{:?}", markdown);
        }
    }

    #[test]
    fn nothing_acts_on_the_display() {
        let hostile = "a\u{1b}[31m\u{202e}b";
        for kind in [MarkupKind::PlainText, MarkupKind::Markdown] {
            let value = shown(hostile, kind);
            assert!(!value.contains(['\u{1b}', '\u{202e}']), "{value:?}");
        }
        let value = shown(hostile, MarkupKind::PlainText);
        assert!(value.ends_with(r"a\u{1b}[31m\u{202e}b"), "{value:?}");
        let title = hint(&rule(hostile, "S"));
        assert_eq!(title.as_deref(), Some(r"a\u{1b}[31m\u{202e}b"));
    }

    #[test]
    fn a_hint_is_one_short_line() {
        assert_eq!(hint(&rule("a\nb  c", "S")).as_deref(), Some("a b c"));
        assert_eq!(hint(&rule(" \n", "S")), None);
        let exact = "é".repeat(HINT_LENGTH);
        assert_eq!(hint(&rule(&exact, "S")), Some(exact));
        let long = format!("{} {}", "é".repeat(HINT_LENGTH - 2), "f".repeat(9));
        let short = format!("{}…", "é".repeat(HINT_LENGTH - 2));
        assert_eq!(hint(&rule(&long, "S")), Some(short));
    }
}
