//! Atlassian Document Format (Jira Cloud descriptions) to plain text — **Visitor**.
//!
//! One line per paragraph, heading, list item and table row, so a line-by-line pattern finds
//! what a person wrote on one line. An unknown node is visited through its children: a new node
//! type on the Atlassian side never fails the conversion.

use serde_json::Value;

/// The plain text of an ADF document. Text that is not a document gives an empty string.
pub(crate) fn to_text(document: &Value) -> String {
    let mut visitor = TextVisitor::default();
    visitor.visit(document);
    visitor.finish()
}

/// Collects the text of the nodes it visits, line by line.
#[derive(Default)]
struct TextVisitor {
    lines: Vec<String>,
    current: String,
}

/// Nodes whose content ends a line.
const BLOCKS: &[&str] = &[
    "paragraph",
    "heading",
    "listItem",
    "taskItem",
    "decisionItem",
    "codeBlock",
    "blockquote",
    "panel",
    "tableRow",
    "rule",
];

impl TextVisitor {
    fn visit(&mut self, node: &Value) {
        let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
        match kind {
            "text" => self.text(node.get("text").and_then(Value::as_str)),
            "hardBreak" => self.end_line(),
            "mention" | "emoji" | "status" | "date" => self.attribute(node, "text"),
            "inlineCard" | "blockCard" | "embedCard" => self.attribute(node, "url"),
            "tableCell" | "tableHeader" => {
                self.separate();
                self.children(node);
            }
            _ if BLOCKS.contains(&kind) => {
                self.end_line();
                self.children(node);
                self.end_line();
            }
            // `doc`, lists, tables, and any node this version does not know.
            _ => self.children(node),
        }
    }

    fn children(&mut self, node: &Value) {
        if let Some(content) = node.get("content").and_then(Value::as_array) {
            for child in content {
                self.visit(child);
            }
        }
    }

    fn text(&mut self, text: Option<&str>) {
        for (index, part) in text.unwrap_or_default().split('\n').enumerate() {
            if index > 0 {
                self.end_line();
            }
            self.current.push_str(part);
        }
    }

    fn attribute(&mut self, node: &Value, name: &str) {
        let value = node
            .get("attrs")
            .and_then(|attrs| attrs.get(name))
            .and_then(Value::as_str);
        self.text(value);
    }

    /// Cells of a row stay on one line, separated by a space.
    fn separate(&mut self) {
        if !self.current.is_empty() && !self.current.ends_with(' ') {
            self.current.push(' ');
        }
    }

    fn end_line(&mut self) {
        let line = self.current.trim_end();
        if !line.is_empty() {
            self.lines.push(line.to_owned());
        }
        self.current.clear();
    }

    fn finish(mut self) -> String {
        self.end_line();
        self.lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn paragraph(text: &str) -> Value {
        json!({"type": "paragraph", "content": [{"type": "text", "text": text}]})
    }

    #[test]
    fn paragraphs_and_list_items_are_lines() {
        let doc = json!({"type": "doc", "version": 1, "content": [
            paragraph("RULE BR-1 : Discount is capped"),
            {"type": "bulletList", "content": [
                {"type": "listItem", "content": [paragraph("one")]},
                {"type": "listItem", "content": [paragraph("two")]}
            ]},
            {"type": "heading", "attrs": {"level": 2}, "content": [
                {"type": "text", "text": "Bold", "marks": [{"type": "strong"}]},
                {"type": "text", "text": " title"}
            ]}
        ]});
        assert_eq!(
            to_text(&doc),
            "RULE BR-1 : Discount is capped\none\ntwo\nBold title"
        );
    }

    #[test]
    fn an_unknown_node_is_visited_through_its_children() {
        let doc = json!({"type": "doc", "content": [
            {"type": "futureContainer", "attrs": {"x": 1}, "content": [paragraph("kept")]},
            {"type": "futureLeaf"}
        ]});
        assert_eq!(to_text(&doc), "kept");
    }

    #[test]
    fn inline_nodes_give_their_text_and_hard_breaks_end_lines() {
        let doc = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
            {"type": "mention", "attrs": {"id": "1", "text": "@Ada"}},
            {"type": "hardBreak"},
            {"type": "inlineCard", "attrs": {"url": "https://example.com"}}
        ]}]});
        assert_eq!(to_text(&doc), "@Ada\nhttps://example.com");
    }

    #[test]
    fn a_value_that_is_not_a_document_gives_no_text() {
        assert_eq!(to_text(&json!(null)), "");
        assert_eq!(to_text(&json!("plain")), "");
    }
}
