//! Text from outside, made safe to show on one line.

/// `text` with each character that would act on the display instead of being shown escaped:
/// control characters, and those that change the direction of the text around them, which
/// could reorder the code beside a hint.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() || turns_text(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether `c` is a bidirectional embedding, override or isolate, or ends one.
fn turns_text(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_acts_on_the_display_is_escaped() {
        assert_eq!(visible("a\u{1b}[31m\n"), r"a\u{1b}[31m\n");
        assert_eq!(visible("VAT \u{202e}x\u{2069}"), r"VAT \u{202e}x\u{2069}");
        let letters = "é 漢 🦀 \\ \u{5e9}\u{5dc}";
        assert_eq!(visible(letters), letters);
    }
}
