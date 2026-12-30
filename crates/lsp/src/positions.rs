//! The one place that converts positions between Rulelink and the protocol.
//!
//! Rulelink gives a place as a byte offset in the text. The protocol gives a line, from 0,
//! and a column in UTF-16 code units, from 0; a line ends at LF, CRLF or a lone CR, which
//! the Annotation scan does not take as the end of a line.
//!
//! A position past the end of its line is taken as the end of that line, and one past the
//! last line as the end of the text.

use std::ops::Range;

use async_lsp::lsp_types::{self, Position};

/// The byte offset in `text` of a position of the protocol. One inside a character is taken
/// as the start of it.
pub fn lsp_to_offset(text: &str, position: Position) -> usize {
    lines(text)
        .nth(position.line as usize)
        .map_or(text.len(), |(start, line)| {
            let mut units = 0;
            let within = line.char_indices().find(|(_, c)| {
                units += c.len_utf16();
                units > position.character as usize
            });
            start + within.map_or(line.len(), |(at, _)| at)
        })
}

/// Gives the positions of the protocol in one text, read once however many are asked for.
pub struct Positions<'a>(Vec<(usize, &'a str)>);

impl<'a> Positions<'a> {
    pub fn of(text: &'a str) -> Self {
        Self(lines(text).collect())
    }

    /// The position at a byte offset. An offset inside a character, or inside what ends a
    /// line, is taken as the start of it.
    pub fn at(&self, offset: usize) -> Position {
        // The first line starts at 0, so there is always one.
        let number = self.0.partition_point(|(start, _)| *start <= offset) - 1;
        let (start, line) = self.0[number];
        let mut end = (offset - start).min(line.len());
        while !line.is_char_boundary(end) {
            end -= 1;
        }
        let units = line[..end].encode_utf16().count();
        let clamped = |count| u32::try_from(count).unwrap_or(u32::MAX);
        Position::new(clamped(number), clamped(units))
    }

    pub fn range(&self, range: &Range<usize>) -> lsp_types::Range {
        lsp_types::Range::new(self.at(range.start), self.at(range.end))
    }
}

/// Each line with the byte offset where it starts, without what ends it. A text that ends
/// with a line break has a last, empty line: an editor can put its cursor there.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let start = next?;
        let rest = &text[start..];
        let (length, ending) = first_break(rest).unwrap_or((rest.len(), 0));
        next = (ending > 0).then_some(start + length + ending);
        Some((start, &rest[..length]))
    })
}

/// Where the first line of `text` ends, and the length of what ends it.
fn first_break(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let at = bytes
        .iter()
        .position(|byte| matches!(byte, b'\n' | b'\r'))?;
    let crlf = bytes[at..].starts_with(b"\r\n");
    Some((at, if crlf { 2 } else { 1 }))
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
            let positions = Positions::of(&text);
            for at in cursors(&text) {
                prop_assert_eq!(lsp_to_offset(&text, positions.at(at)), at);
            }
        }

        #[test]
        fn any_position_gives_a_character_boundary(
            text in TEXT, line in 0_u32..30, column in 0_u32..60,
        ) {
            let at = lsp_to_offset(&text, Position::new(line, column));
            prop_assert!(text.is_char_boundary(at));
        }

        #[test]
        fn any_offset_gives_a_position(text in TEXT, at in 0_usize..200) {
            let _ = Positions::of(&text).at(at);
        }
    }

    #[test]
    fn the_protocol_counts_utf_16_units() {
        let text = "x\n🦀é // @rule RULE-1";
        let at = text.find("RULE-1").unwrap_or_default();
        assert_eq!(Positions::of(text).at(at), Position::new(1, 13));
    }

    #[test]
    fn a_lone_carriage_return_ends_a_line() {
        let text = "a\rb";
        assert_eq!(Positions::of(text).at(2), Position::new(1, 0));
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
