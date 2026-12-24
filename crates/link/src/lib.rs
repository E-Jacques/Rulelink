//! Code linking: the Annotation grammar and the index of where each Rule is cited.
//!
//! Lexical and language-agnostic: an Annotation is `@rule` followed by Identifiers, on a line
//! that has a comment opener before it. No syntax tree, no enclosing symbol.

mod context;

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use rulelink_model::RuleId;

pub use context::{Cited, ContextReportV1, cited_rules};

/// The tag that introduces an Annotation.
const TAG: &str = "@rule";

/// Comment openers recognised anywhere before the tag: they are rare enough in code that a
/// trailing comment (`x = 1 # @rule ...`) is worth a few false positives inside string literals.
const TRAILING_COMMENT_OPENERS: [&str; 5] = ["//", "#", "--", "/*", "<!--"];

/// Comment openers recognised only at the start of a line (`;` in Lisp, ini and assembly, `%`
/// in TeX and Matlab). Anywhere else they are code: statement end, modulo, a format string.
const LEADING_COMMENT_OPENERS: [&str; 2] = [";", "%"];

/// A line that starts with this continues a block comment (` * @rule ...`).
const BLOCK_COMMENT_CONTINUATION: char = '*';

/// Separates Identifiers in a list, besides whitespace.
const IDENTIFIER_SEPARATOR: char = ',';

/// Punctuation that may follow an Identifier in prose and is not part of it.
const TRAILING_PUNCTUATION: [char; 7] = ['.', ':', ';', ')', ']', '"', '\''];

/// One place that cites a Rule.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location {
    /// File, relative to the project root, `/`-separated.
    pub path: String,
    /// Line, starting at 1.
    pub line: u32,
}

/// One Identifier that an Annotation cites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Citation {
    /// The Identifier. A Rule may have it or not.
    pub id: RuleId,
    /// Line, starting at 1.
    pub line: u32,
    /// Where the Identifier is in the text, in bytes, without the punctuation after it.
    pub range: Range<usize>,
}

/// The Identifiers cited by the Annotations in `text`, in the order of the text.
///
/// An `@rule` with no valid Identifier after it is not an Annotation and is dropped.
///
/// ```
/// let text = "// @rule RULE-1, RULE-2.";
/// let cited: Vec<_> = rulelink_link::citations(text)
///     .into_iter()
///     .map(|citation| &text[citation.range])
///     .collect();
/// assert_eq!(cited, ["RULE-1", "RULE-2"]);
/// ```
#[must_use]
pub fn citations(text: &str) -> Vec<Citation> {
    let mut found = Vec::new();
    let mut start = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        for (at, id) in line_identifiers(line) {
            let from = start + at;
            found.push(Citation {
                range: from..from + id.0.len(),
                line: number,
                id,
            });
        }
        start += line.len();
    }
    found
}

/// The Identifiers of [`citations`], each with its 1-based line.
#[must_use]
pub fn annotations(text: &str) -> Vec<(RuleId, u32)> {
    citations(text)
        .into_iter()
        .map(|citation| (citation.id, citation.line))
        .collect()
}

/// Identifiers of every Annotation on one line, each with the byte where it starts.
fn line_identifiers(line: &str) -> Vec<(usize, RuleId)> {
    let mut ids = Vec::new();
    for (at, _) in line.match_indices(TAG) {
        let list = at + TAG.len();
        let (before, after) = (&line[..at], &line[list..]);
        let spaced = after.chars().next().is_some_and(char::is_whitespace);
        if spaced && in_comment(before) {
            ids.extend(identifier_list(after).map(|(at, id)| (list + at, id)));
        }
    }
    ids
}

/// Whether the text before the tag puts it inside a comment.
///
/// Lexical, so approximate: an opener inside a string literal earlier on the line (`"a // b"`)
/// still counts. A lone `<` or `/` is not an opener; only the whole opener (`<!--`, `//`) is.
fn in_comment(before: &str) -> bool {
    let start = before.trim_start();
    start.starts_with(BLOCK_COMMENT_CONTINUATION)
        || LEADING_COMMENT_OPENERS.iter().any(|o| start.starts_with(o))
        || TRAILING_COMMENT_OPENERS.iter().any(|o| before.contains(o))
}

/// The leading Identifiers of `text`, separated by spaces or commas, each with the byte where
/// it starts; stops at anything else (`--`, `*/`, `-->`, a note).
fn identifier_list(text: &str) -> impl Iterator<Item = (usize, RuleId)> + '_ {
    let separates = |c: char| c.is_whitespace() || c == IDENTIFIER_SEPARATOR;
    let mut next = 0;
    text.split_inclusive(separates)
        .map(move |piece| {
            let start = next;
            next += piece.len();
            (start, piece.trim_end_matches(separates))
        })
        .filter(|(_, token)| !token.is_empty())
        .map(|(start, token)| (start, token.trim_end_matches(TRAILING_PUNCTUATION)))
        .map_while(|(start, token)| {
            let id = RuleId(token.to_owned());
            id.is_well_formed().then_some((start, id))
        })
}

/// Where each Rule is cited, built file by file.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LinkIndex {
    by_rule: HashMap<RuleId, Vec<Location>>,
    /// Every file read, with or without an Annotation.
    files: BTreeSet<String>,
}

impl LinkIndex {
    /// An index with no Annotation.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records every Annotation of `text`, the content of the file `path`.
    pub fn add_file(&mut self, path: &str, text: &str) {
        self.files.insert(path.to_owned());
        for (id, line) in annotations(text) {
            let locations = self.by_rule.entry(id).or_default();
            let location = Location {
                path: path.to_owned(),
                line,
            };
            // Two Annotations of one Rule on one line are one location.
            if !locations.contains(&location) {
                locations.push(location);
            }
        }
    }

    /// The path of every file read, whether it cites a Rule or not, in path order.
    ///
    /// ```
    /// let mut index = rulelink_link::LinkIndex::new();
    /// index.add_file("src/b.rs", "no annotation");
    /// index.add_file("src/a.rs", "// @rule RULE-1");
    /// assert_eq!(index.files().collect::<Vec<_>>(), ["src/a.rs", "src/b.rs"]);
    /// ```
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(String::as_str)
    }

    /// The Identifiers that at least one Annotation cites, in no particular order.
    pub fn cited(&self) -> impl Iterator<Item = &RuleId> {
        self.by_rule.keys()
    }

    /// The places that cite `id`, sorted by path then line; empty if there are none.
    #[must_use]
    pub fn locations(&self, id: &RuleId) -> Vec<Location> {
        let mut found = self.by_rule.get(id).cloned().unwrap_or_default();
        found.sort();
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(text: &str) -> Vec<(String, u32)> {
        annotations(text)
            .into_iter()
            .map(|(id, line)| (id.0, line))
            .collect()
    }

    #[test]
    fn finds_annotations_after_every_common_comment_opener() {
        for line in [
            "// @rule RULE-1",
            "x = 1 # @rule RULE-1",
            "-- @rule RULE-1",
            "/* @rule RULE-1 */",
            "<!-- @rule RULE-1 -->",
            " * @rule RULE-1",
            "; @rule RULE-1",
            "% @rule RULE-1",
        ] {
            assert_eq!(ids(line), [("RULE-1".to_owned(), 1)], "{line}");
        }
    }

    #[test]
    fn an_identifier_list_stops_at_a_note_or_a_closer() {
        assert_eq!(ids("// @rule RULE-1, RULE-2 RULE-3 -- RULE-4").len(), 3);
        assert_eq!(ids("/* @rule RULE-1 */ RULE-9").len(), 1);
    }

    #[test]
    fn trailing_punctuation_does_not_hide_an_annotation() {
        for line in [
            "// @rule RULE-1.",
            "// @rule RULE-1: why",
            "// see (@rule RULE-1)",
        ] {
            assert_eq!(ids(line), [("RULE-1".to_owned(), 1)], "{line}");
        }
    }

    #[test]
    fn text_outside_a_comment_or_without_an_identifier_is_not_an_annotation() {
        assert_eq!(ids("let s = \"@rule RULE-1\";").len(), 0);
        assert_eq!(ids("// @rule").len(), 0);
        assert_eq!(ids("// @rule rule-1").len(), 0);
        assert_eq!(ids("// @rules RULE-1").len(), 0);
        assert_eq!(ids("// @ruleRULE-1").len(), 0);
    }

    #[test]
    fn semicolon_and_percent_open_a_comment_only_at_the_start_of_a_line() {
        assert_eq!(ids("  ; @rule RULE-1").len(), 1);
        assert_eq!(ids("foo(); @rule RULE-1").len(), 0);
        assert_eq!(ids("printf(\"100%\") @rule RULE-1").len(), 0);
    }

    #[test]
    fn a_lone_angle_bracket_or_slash_is_not_an_opener() {
        assert_eq!(ids("if a < b @rule RULE-1").len(), 0);
        assert_eq!(ids("a / b @rule RULE-1").len(), 0);
    }

    #[test]
    fn lines_are_one_based_and_several_annotations_are_all_reported() {
        assert_eq!(
            ids("a\n// @rule RULE-1\n\n# @rule RULE-2 @rule RULE-3"),
            [
                ("RULE-1".to_owned(), 2),
                ("RULE-2".to_owned(), 4),
                ("RULE-3".to_owned(), 4)
            ]
        );
    }

    #[test]
    fn the_range_of_a_citation_is_its_identifier_whatever_surrounds_it() {
        let text = "é\r\n# 🦀 @rule\u{a0}RULE-1,, \tRULE-2.\u{2003}RULE-3 @rule RULE-4)\r\n\n// @rule RULE-5";
        let found: Vec<_> = citations(text)
            .into_iter()
            .map(|c| (c.id.0 == text[c.range.clone()], c.id.0, c.line))
            .collect();
        let expected = [(1, 2), (2, 2), (3, 2), (4, 2), (5, 4)];
        assert_eq!(
            found,
            expected.map(|(number, line)| (true, format!("RULE-{number}"), line))
        );
    }

    #[test]
    fn the_index_sorts_locations_and_merges_duplicates() {
        let mut index = LinkIndex::new();
        index.add_file("b.rs", "// @rule RULE-1\n");
        index.add_file("a.rs", "x\n// @rule RULE-1 @rule RULE-1\n// @rule RULE-1\n");
        let id = RuleId("RULE-1".to_owned());
        let got: Vec<_> = index
            .locations(&id)
            .into_iter()
            .map(|l| (l.path, l.line))
            .collect();
        assert_eq!(
            got,
            [("a.rs".into(), 2), ("a.rs".into(), 3), ("b.rs".into(), 1)]
        );
        assert_eq!(index.locations(&RuleId("RULE-2".to_owned())).len(), 0);
    }
}
