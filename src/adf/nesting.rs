//! Keeps markdown → ADF nesting inside the ADF schema. Markdown lets any
//! block sit in a block quote or list item; ADF's `blockquote` and `listItem`
//! hold only paragraphs, lists and code blocks. When one of those frames
//! closes, its other children are rewritten, never dropping text:
//!
//! - a heading becomes a paragraph whose text is bold;
//! - a nested block quote is unwrapped: its children (already rewritten when
//!   it closed) join the parent in its place;
//! - a rule is dropped (it holds no text, and a literal `---` paragraph
//!   would read as noise);
//! - a table becomes one paragraph per row, cells separated by ` | `, the
//!   header row in bold. Hoisting the table out would move it past the rest
//!   of the list or quote, which reorders the text.

use serde_json::{Value, json};

use super::inline_adf;
use super::node_type;

/// `children` of a block quote or list item, rewritten so each is a block
/// both may hold.
pub(super) fn nestable(children: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::with_capacity(children.len());
    for node in children {
        match node_type(&node) {
            "heading" => out.push(paragraph(inline_adf::embolden(inline(node)))),
            "blockquote" => out.extend(blocks(node)),
            "rule" => {}
            "table" => out.extend(blocks(node).into_iter().filter_map(row)),
            _ => out.push(node),
        }
    }
    out
}

/// A table row as one paragraph, or `None` when every cell is empty.
fn row(row: Value) -> Option<Value> {
    let mut content = Vec::new();
    let mut any = false;
    for (i, cell) in blocks(row).into_iter().enumerate() {
        let header = node_type(&cell) == "tableHeader";
        if i > 0 {
            content.push(json!({"type": "text", "text": " | "}));
        }
        // GFM cells hold exactly one paragraph.
        for block in blocks(cell) {
            let inline = inline(block);
            any |= !inline.is_empty();
            content.extend(if header {
                inline_adf::embolden(inline)
            } else {
                inline
            });
        }
    }
    any.then(|| paragraph(inline_adf::tidy(content, None)))
}

fn paragraph(content: Vec<Value>) -> Value {
    json!({"type": "paragraph", "content": content})
}

/// A node's `content`, taken.
fn blocks(mut node: Value) -> Vec<Value> {
    match node.get_mut("content").map(Value::take) {
        Some(Value::Array(content)) => content,
        _ => Vec::new(),
    }
}

fn inline(node: Value) -> Vec<Value> {
    blocks(node)
}
