//! The one place that converts positions between Rulelink and the protocol.
//!
//! | | Rulelink | Protocol |
//! | --- | --- | --- |
//! | First line | 1 | 0 |
//! | Column, from 0 | characters | UTF-16 code units |
//! | A line ends at | LF, CRLF | LF, CRLF, a lone CR |
//!
//! Lines do not always match, so a conversion goes through the byte offset in the text.
//! A position past the end of its line is taken as the end of that line, and one past the
//! last line as the end of the text.

use async_lsp::lsp_types::Position;

/// A position as Rulelink counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code, reason = "used by hover, #138"))]
pub struct CharPosition {
    /// Line, starting at 1.
    pub line: u32,
    /// Characters before the position on its line.
    pub column: u32,
}

/// What ends a line.
#[derive(Clone, Copy)]
enum Breaks {
    /// LF and CRLF, as [`str::lines`].
    #[cfg_attr(not(test), expect(dead_code, reason = "used by hover, #138"))]
    Rulelink,
    /// Also a lone CR.
    Protocol,
}

/// The byte offset in `text` of a position of the protocol. One inside a character is taken
/// as the start of it.
pub fn lsp_to_offset(text: &str, position: Position) -> usize {
    offset(text, Breaks::Protocol, position.line, |line| {
        let mut units = 0;
        line.char_indices()
            .find(|(_, c)| {
                units += c.len_utf16();
                units > position.character as usize
            })
            .map_or(line.len(), |(at, _)| at)
    })
}

/// The position of the protocol at a byte offset of `text`.
#[cfg_attr(not(test), expect(dead_code, reason = "used by hover, #138"))]
pub fn offset_to_lsp(text: &str, offset: usize) -> Position {
    let (line, before) = locate(text, Breaks::Protocol, offset);
    Position::new(line, count(before.encode_utf16()))
}

/// The byte offset in `text` of a position of Rulelink.
#[cfg_attr(not(test), expect(dead_code, reason = "used by hover, #138"))]
pub fn rulelink_to_offset(text: &str, position: CharPosition) -> usize {
    let line = position.line.saturating_sub(1);
    offset(text, Breaks::Rulelink, line, |line| {
        line.char_indices()
            .nth(position.column as usize)
            .map_or(line.len(), |(at, _)| at)
    })
}

/// The position of Rulelink at a byte offset of `text`.
#[cfg_attr(not(test), expect(dead_code, reason = "used by hover, #138"))]
pub fn offset_to_rulelink(text: &str, offset: usize) -> CharPosition {
    let (line, before) = locate(text, Breaks::Rulelink, offset);
    CharPosition {
        line: line.saturating_add(1),
        column: count(before.chars()),
    }
}

/// The byte offset of a place on a line, counted from 0. `within` finds it in the text of
/// the line, without what ends it.
fn offset(text: &str, breaks: Breaks, line: u32, within: impl Fn(&str) -> usize) -> usize {
    lines(text, breaks)
        .nth(line as usize)
        .map_or(text.len(), |(start, content)| start + within(content))
}

/// The line that holds a byte offset, counted from 0, and its text before the offset. An
/// offset inside a character, or inside what ends a line, is taken as the start of it.
#[cfg_attr(not(test), expect(dead_code, reason = "used by hover, #138"))]
fn locate(text: &str, breaks: Breaks, offset: usize) -> (u32, &str) {
    let (number, (start, content)) = lines(text, breaks)
        .enumerate()
        .take_while(|(_, (start, _))| *start <= offset)
        .last()
        .unwrap_or((0, (0, "")));
    let mut end = (offset - start).min(content.len());
    while !content.is_char_boundary(end) {
        end -= 1;
    }
    (u32::try_from(number).unwrap_or(u32::MAX), &content[..end])
}

/// Each line with the byte offset where it starts, without what ends it. A text that ends
/// with a line break has a last, empty line: an editor can put its cursor there.
fn lines(text: &str, breaks: Breaks) -> impl Iterator<Item = (usize, &str)> {
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let start = next?;
        let rest = &text[start..];
        let (length, ending) = first_break(rest, breaks).unwrap_or((rest.len(), 0));
        next = (ending > 0).then_some(start + length + ending);
        Some((start, &rest[..length]))
    })
}

/// Where the first line of `text` ends, and the length of what ends it.
fn first_break(text: &str, breaks: Breaks) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    bytes.iter().enumerate().find_map(|(at, byte)| match byte {
        b'\n' => Some((at, 1)),
        b'\r' if bytes.get(at + 1) == Some(&b'\n') => Some((at, 2)),
        b'\r' if matches!(breaks, Breaks::Protocol) => Some((at, 1)),
        _ => None,
    })
}

#[cfg_attr(not(test), expect(dead_code, reason = "used by hover, #138"))]
fn count(items: impl Iterator) -> u32 {
    u32::try_from(items.count()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// Letters of 1 to 4 bytes, some outside the Basic Multilingual Plane, a joined emoji,
    /// and every way to end a line.
    const TEXT: &str = "(a|é|漢|🦀|𝒳|👩\u{200d}💻|\r\n|\n|\r){0,24}";

    /// The offsets a cursor can be at: not inside a character, nor inside a CRLF.
    fn cursors(text: &str) -> impl Iterator<Item = usize> + '_ {
        (0..=text.len())
            .filter(|at| text.is_char_boundary(*at))
            .filter(|at| !(text[..*at].ends_with('\r') && text[*at..].starts_with('\n')))
    }

    proptest! {
        #[test]
        fn both_conversions_undo_themselves(text in TEXT) {
            for at in cursors(&text) {
                prop_assert_eq!(lsp_to_offset(&text, offset_to_lsp(&text, at)), at);
                prop_assert_eq!(rulelink_to_offset(&text, offset_to_rulelink(&text, at)), at);
            }
        }

        #[test]
        fn rulelink_lines_are_those_of_the_annotation_scan(text in TEXT) {
            for (index, line) in text.lines().enumerate() {
                let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
                let start = rulelink_to_offset(&text, CharPosition { line: number, column: 0 });
                prop_assert!(text[start..].starts_with(line));
                let end = offset_to_rulelink(&text, start + line.len());
                prop_assert_eq!(end.line, number);
                prop_assert_eq!(end.column as usize, line.chars().count());
            }
        }

        #[test]
        fn any_position_gives_a_character_boundary(
            text in TEXT, line in 0_u32..30, column in 0_u32..60,
        ) {
            let at = lsp_to_offset(&text, Position::new(line, column));
            prop_assert!(text.is_char_boundary(at));
            let at = rulelink_to_offset(&text, CharPosition { line, column });
            prop_assert!(text.is_char_boundary(at));
        }

        #[test]
        fn any_offset_gives_a_position(text in TEXT, at in 0_usize..200) {
            let _ = (offset_to_lsp(&text, at), offset_to_rulelink(&text, at));
        }
    }

    #[test]
    fn the_protocol_counts_utf_16_units_and_rulelink_characters() {
        let text = "x\n🦀é // @rule RULE-1";
        let at = text.find("RULE-1").unwrap_or_default();
        assert_eq!(offset_to_lsp(text, at), Position::new(1, 13));
        let (line, column) = (2, 12);
        assert_eq!(offset_to_rulelink(text, at), CharPosition { line, column });
    }

    #[test]
    fn a_lone_carriage_return_ends_a_line_for_the_protocol_only() {
        let text = "a\rb";
        assert_eq!(offset_to_lsp(text, 2), Position::new(1, 0));
        let (line, column) = (1, 2);
        assert_eq!(offset_to_rulelink(text, 2), CharPosition { line, column });
    }

    #[test]
    fn a_position_past_the_end_is_the_end() {
        assert_eq!(lsp_to_offset("ab\r\ncd", Position::new(0, 9)), 2);
        assert_eq!(lsp_to_offset("ab\r\ncd", Position::new(7, 0)), 6);
        assert_eq!(lsp_to_offset("ab\n", Position::new(1, 0)), 3);
    }

    #[test]
    fn a_position_inside_a_character_is_its_start() {
        assert_eq!(lsp_to_offset("a🦀", Position::new(0, 2)), 1);
    }
}
