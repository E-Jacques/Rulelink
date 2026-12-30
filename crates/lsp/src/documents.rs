//! The documents open in the editor, as it shows them: saved or not.

use std::collections::HashMap;

use async_lsp::lsp_types::{TextDocumentContentChangeEvent, Url};

use crate::positions::lsp_to_offset;

/// The text of every open document.
#[derive(Debug, Default)]
pub struct Documents(HashMap<Url, String>);

impl Documents {
    /// Starts following a document.
    pub fn open(&mut self, uri: Url, text: String) {
        self.0.insert(uri, text);
    }

    /// Applies `changes` in order: each one is written against the text the one before it
    /// left. Does nothing for a document that is not open.
    pub fn change(&mut self, uri: &Url, changes: Vec<TextDocumentContentChangeEvent>) {
        let Some(text) = self.0.get_mut(uri) else {
            return;
        };
        for change in changes {
            match change.range {
                Some(range) => {
                    let start = lsp_to_offset(text, range.start);
                    // An end before the start would panic: it replaces nothing.
                    let end = lsp_to_offset(text, range.end).max(start);
                    text.replace_range(start..end, &change.text);
                }
                None => *text = change.text,
            }
        }
    }

    /// Stops following a document.
    pub fn close(&mut self, uri: &Url) {
        self.0.remove(uri);
    }

    /// The text of an open document.
    #[cfg_attr(not(test), expect(dead_code, reason = "read by hover, #138"))]
    pub fn text(&self, uri: &Url) -> Option<&str> {
        self.0.get(uri).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use async_lsp::lsp_types::{Position, Range};
    use proptest::prelude::*;

    use super::*;
    use crate::positions::offset_to_lsp;

    fn uri() -> Url {
        Url::parse("file:///a.rs").unwrap_or_else(|e| panic!("{e}"))
    }

    fn opened(text: &str) -> Documents {
        let mut documents = Documents::default();
        documents.open(uri(), text.to_owned());
        documents
    }

    fn replace(start: Position, end: Position, text: &str) -> TextDocumentContentChangeEvent {
        TextDocumentContentChangeEvent {
            range: Some(Range::new(start, end)),
            range_length: None,
            text: text.to_owned(),
        }
    }

    #[test]
    fn changes_are_applied_one_after_the_other() {
        let mut documents = opened("// 🦀 @rule RULE-1\n");
        documents.change(
            &uri(),
            vec![
                replace(Position::new(0, 0), Position::new(0, 0), "x\n"),
                replace(Position::new(1, 12), Position::new(1, 18), "RULE-2"),
            ],
        );
        assert_eq!(documents.text(&uri()), Some("x\n// 🦀 @rule RULE-2\n"));
    }

    #[test]
    fn a_change_without_a_range_replaces_the_text() {
        let mut documents = opened("a");
        let whole = TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: "b".to_owned(),
        };
        documents.change(&uri(), vec![whole]);
        assert_eq!(documents.text(&uri()), Some("b"));
    }

    #[test]
    fn a_reversed_range_only_inserts() {
        let mut documents = opened("abc");
        let reversed = replace(Position::new(0, 2), Position::new(0, 1), "-");
        documents.change(&uri(), vec![reversed]);
        assert_eq!(documents.text(&uri()), Some("ab-c"));
    }

    #[test]
    fn a_closed_document_is_forgotten_and_cannot_change() {
        let mut documents = opened("a");
        documents.close(&uri());
        let start = Position::new(0, 0);
        documents.change(&uri(), vec![replace(start, start, "b")]);
        assert_eq!(documents.text(&uri()), None);
    }

    proptest! {
        /// Whatever is typed over, the server and the editor hold the same text.
        #[test]
        fn a_change_replaces_what_the_editor_selected(
            before in "(a|🦀|é|\n){0,8}", selected in "(b|𝒳|\n){0,8}",
            after in "(c|漢|\n){0,8}", typed in "(d|🎉|\r\n){0,8}",
        ) {
            let text = format!("{before}{selected}{after}");
            let mut documents = opened(&text);
            let start = offset_to_lsp(&text, before.len());
            let end = offset_to_lsp(&text, before.len() + selected.len());
            documents.change(&uri(), vec![replace(start, end, &typed)]);
            let expected = format!("{before}{typed}{after}");
            prop_assert_eq!(documents.text(&uri()), Some(expected.as_str()));
        }
    }
}
