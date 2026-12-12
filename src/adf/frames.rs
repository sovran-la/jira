//! The block frames markdown → ADF builds, and the ADF nodes each becomes
//! when it closes.

use serde_json::{Value, json};

use super::smart_links::Site;
use super::{inline_adf, nesting};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Kind {
    Doc,
    Paragraph,
    /// Inline content arriving straight in a list item (tight lists) or a
    /// block quote: wrapped in a paragraph that closes at the next block.
    ImplicitParagraph,
    Heading(u8),
    BlockQuote,
    BulletList,
    OrderedList(u64),
    Item,
    CodeBlock(Option<String>),
    HtmlBlock,
    Table,
    Row,
    Cell {
        header: bool,
    },
    /// A container past the nesting cap; its content goes to the nearest
    /// real frame below it.
    Passthrough,
}

pub(super) struct Frame {
    pub(super) kind: Kind,
    pub(super) children: Vec<Value>,
    /// Raw text for code and HTML blocks.
    pub(super) text: String,
}

pub(super) fn frame(kind: Kind) -> Frame {
    Frame {
        kind,
        children: Vec::new(),
        text: String::new(),
    }
}

impl Frame {
    /// The ADF nodes a closed frame turns into (none, one, or a passthrough's
    /// children). Inline children are tidied here.
    pub(super) fn build(self, site: Option<&Site>) -> Vec<Value> {
        let tidy = |inline| inline_adf::tidy(inline, site);
        let content = self.children;
        let node = match self.kind {
            Kind::Doc | Kind::Passthrough => return content,
            // Markdown has no empty paragraph; list items and quotes that
            // need a block get one back from `non_empty`.
            Kind::Paragraph | Kind::ImplicitParagraph => match tidy(content) {
                content if content.is_empty() => return Vec::new(),
                content => paragraph(content),
            },
            Kind::Heading(level) => json!({
                "type": "heading",
                "attrs": {"level": level},
                "content": tidy(content),
            }),
            Kind::BlockQuote => json!({
                "type": "blockquote",
                "content": non_empty(nesting::nestable(content)),
            }),
            Kind::BulletList => json!({"type": "bulletList", "content": content}),
            Kind::OrderedList(order) => json!({
                "type": "orderedList",
                "attrs": {"order": order},
                "content": content,
            }),
            Kind::Item => json!({
                "type": "listItem",
                "content": non_empty(nesting::nestable(content)),
            }),
            Kind::CodeBlock(language) => code_block(&self.text, language),
            Kind::HtmlBlock => match html_block(&self.text).map(tidy) {
                Some(content) if !content.is_empty() => paragraph(content),
                _ => return Vec::new(),
            },
            Kind::Table => json!({"type": "table", "content": content}),
            Kind::Row => json!({"type": "tableRow", "content": content}),
            Kind::Cell { header } => json!({
                "type": if header { "tableHeader" } else { "tableCell" },
                "content": [paragraph(tidy(content))],
            }),
        };
        vec![node]
    }
}

fn paragraph(content: Vec<Value>) -> Value {
    json!({"type": "paragraph", "content": content})
}

/// List items and block quotes must hold at least one block.
fn non_empty(content: Vec<Value>) -> Vec<Value> {
    if content.is_empty() {
        vec![paragraph(Vec::new())]
    } else {
        content
    }
}

fn code_block(text: &str, language: Option<String>) -> Value {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let content: Vec<Value> = if text.is_empty() {
        Vec::new()
    } else {
        vec![json!({"type": "text", "text": text})]
    };
    match language {
        Some(language) => json!({
            "type": "codeBlock",
            "attrs": {"language": language},
            "content": content,
        }),
        None => json!({"type": "codeBlock", "content": content}),
    }
}

/// Raw HTML is kept as the literal text it was, one line per hard break,
/// with each line trimmed the way a paragraph's lines are.
fn html_block(html: &str) -> Option<Vec<Value>> {
    let html = html.trim();
    if html.is_empty() {
        return None;
    }
    let mut content = Vec::new();
    for (i, line) in html.lines().enumerate() {
        if i > 0 {
            content.push(json!({"type": "hardBreak"}));
        }
        let line = line.trim_matches([' ', '\t']);
        if !line.is_empty() {
            content.push(json!({"type": "text", "text": line}));
        }
    }
    Some(content)
}
