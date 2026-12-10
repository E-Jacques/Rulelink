//! Jira wiki markup (Data Center descriptions) to plain text, line by line.
//!
//! Only the markers that would stand in the way of a line-by-line pattern are removed:
//! headings (`h1.`), list bullets, `{code}`-like macros and `*bold*`. Anything else is kept
//! as written.

/// Heading markers, `h1.` to `h6.`, followed by a space.
const HEADINGS: &[&str] = &["h1. ", "h2. ", "h3. ", "h4. ", "h5. ", "h6. "];

/// Macros that only frame text.
const MACROS: &[&str] = &["code", "noformat", "quote", "panel", "color"];

/// Macros whose content is kept verbatim: no marker inside them is removed.
const VERBATIM: &[&str] = &["{code", "{noformat"];

/// The plain text of wiki markup, with Windows line breaks read as line feeds.
pub(crate) fn to_text(markup: &str) -> String {
    let mut verbatim = false;
    let mut lines = Vec::new();
    for raw in markup.lines() {
        // A line holding an opening or closing `{code}` switches the mode; its text is read
        // as markup with the macro removed.
        let toggles = VERBATIM
            .iter()
            .map(|open| raw.matches(open).count())
            .sum::<usize>()
            % 2
            == 1;
        let text = if verbatim && !toggles {
            raw.trim().to_owned()
        } else {
            line(raw)
        };
        if toggles {
            verbatim = !verbatim;
        }
        if !text.is_empty() {
            lines.push(text);
        }
    }
    lines.join("\n")
}

fn line(raw: &str) -> String {
    let mut text = without_macros(raw.trim());
    for heading in HEADINGS {
        if let Some(rest) = text.strip_prefix(heading) {
            text = rest.to_owned();
        }
    }
    let text = without_bullet(&text);
    without_bold(text).trim().to_owned()
}

/// `{code}`, `{code:java}`, `{noformat}`… removed wherever they stand.
fn without_macros(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        let inner = &rest[start + 1..start + end];
        let name = inner.split(':').next().unwrap_or_default();
        out.push_str(&rest[..start]);
        if !MACROS.contains(&name) {
            out.push_str(&rest[start..=start + end]);
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

/// `* item`, `** item`, `# item`, `- item`: the bullet and its space.
fn without_bullet(line: &str) -> &str {
    let marks = line
        .find(|c: char| !matches!(c, '*' | '#' | '-'))
        .unwrap_or(line.len());
    if marks > 0 && line[marks..].starts_with(' ') {
        &line[marks + 1..]
    } else {
        line
    }
}

/// `*bold*` becomes `bold`: a `*` that opens a word or closes one is removed.
fn without_bold(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let space = |i: Option<usize>| {
        i.and_then(|i| chars.get(i))
            .is_none_or(|c| !c.is_alphanumeric())
    };
    chars
        .iter()
        .enumerate()
        .filter(|&(i, c)| {
            let before = space(i.checked_sub(1));
            let after = space(i.checked_add(1));
            !(*c == '*' && before != after)
        })
        .map(|(_, c)| *c)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_are_removed_and_lines_kept() {
        let markup = "h2. Rules\r\n* RULE BR-1 : *Discount* is capped\r\n{code:java}\r\n* x = *p;\r\n{code}\r\n\r\n# second";
        assert_eq!(
            to_text(markup),
            "Rules\nRULE BR-1 : Discount is capped\n* x = *p;\nsecond"
        );
    }

    #[test]
    fn other_braces_and_lone_stars_are_kept() {
        assert_eq!(to_text("a {b} 2 * 3 = 6"), "a {b} 2 * 3 = 6");
    }
}
