//! ADF → markdown, block level. Each block renders to lines; containers
//! (lists, quotes, panels) prefix their children's lines.

use serde_json::Value;

use super::inline_items::attachment;
use super::inline_md::{self, Mode};
use super::lists_md::{item_body, list};
use super::{attr_str, children, escape, node_type, table_md};

/// Past this depth blocks render as their plain text, so hostile nesting
/// cannot exhaust the stack.
const MAX_DEPTH: usize = 48;

/// Node types that are inline content; a run of them met where blocks are
/// expected is rendered as one paragraph.
const INLINE: [&str; 10] = [
    "text",
    "hardBreak",
    "mention",
    "emoji",
    "inlineCard",
    "date",
    "status",
    "mediaInline",
    "placeholder",
    "inlineExtension",
];

pub(super) fn render(doc: &Value) -> String {
    let lines = match doc {
        Value::Array(nodes) => blocks(nodes, false, 0),
        _ if node_type(doc) == "doc" => blocks(children(doc), false, 0),
        _ => blocks(std::slice::from_ref(doc), false, 0),
    };
    lines.join("\n")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Paragraph,
    BulletList,
    OrderedList,
    Other,
}

pub(super) struct Block {
    pub(super) lines: Vec<String>,
    pub(super) kind: Kind,
    /// For lists: whether the list could start right under a paragraph
    /// without a blank line (non-empty first item; ordered ones start at 1).
    pub(super) can_interrupt: bool,
}

/// Renders sibling blocks separated by blank lines. Inside a list item
/// (`in_item`), a list straight after a paragraph is kept tight.
pub(super) fn blocks(nodes: &[Value], in_item: bool, depth: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut prev: Option<Kind> = None;
    let mut alternate = false;
    let mut i = 0;
    while i < nodes.len() {
        let inline_run = nodes[i..].iter().take_while(|n| is_inline(n)).count();
        let block = if inline_run > 0 {
            let run = &nodes[i..i + inline_run];
            i += inline_run;
            paragraph(run)
        } else {
            let node = &nodes[i];
            i += 1;
            // Two lists of the same kind in a row would merge into one in
            // markdown, so the second uses the other marker.
            let kind = list_kind(node);
            alternate = kind.is_some() && prev == kind && !alternate;
            block(node, alternate, depth)
        };
        let Some(block) = block.filter(|b| !b.lines.is_empty()) else {
            continue;
        };
        if let Some(prev_kind) = prev {
            let tight = in_item
                && prev_kind == Kind::Paragraph
                && matches!(block.kind, Kind::BulletList | Kind::OrderedList)
                && block.can_interrupt;
            if !tight {
                lines.push(String::new());
            }
        }
        if block.kind != Kind::BulletList && block.kind != Kind::OrderedList {
            alternate = false;
        }
        prev = Some(block.kind);
        lines.extend(block.lines);
    }
    lines
}

fn is_inline(node: &Value) -> bool {
    let kind = node_type(node);
    INLINE.contains(&kind)
        || (!known_block(kind) && node.get("content").is_none() && node.get("text").is_some())
}

fn known_block(kind: &str) -> bool {
    matches!(
        kind,
        "doc"
            | "paragraph"
            | "heading"
            | "bulletList"
            | "orderedList"
            | "listItem"
            | "blockquote"
            | "codeBlock"
            | "rule"
            | "table"
            | "panel"
            | "expand"
            | "nestedExpand"
            | "taskList"
            | "taskItem"
            | "decisionList"
            | "decisionItem"
            | "blockCard"
            | "embedCard"
            | "mediaSingle"
            | "mediaGroup"
            | "media"
    )
}

fn list_kind(node: &Value) -> Option<Kind> {
    match node_type(node) {
        "bulletList" | "taskList" | "decisionList" => Some(Kind::BulletList),
        "orderedList" => Some(Kind::OrderedList),
        _ => None,
    }
}

fn block(node: &Value, alternate: bool, depth: usize) -> Option<Block> {
    if depth > MAX_DEPTH {
        return paragraph_text(plain_text(node));
    }
    let depth = depth + 1;
    let content = children(node);
    let lines = match node_type(node) {
        "paragraph" | "mediaSingle" | "mediaGroup" => return paragraph(content),
        "heading" => vec![heading(node)],
        "bulletList" => return Some(list(content, None, alternate, depth)),
        "orderedList" => {
            let start = node
                .get("attrs")
                .and_then(|a| a.get("order"))
                .and_then(Value::as_u64)
                .unwrap_or(1)
                .min(999_999_999);
            return Some(list(content, Some(start), alternate, depth));
        }
        "taskList" | "decisionList" => return Some(list(content, None, alternate, depth)),
        "listItem" | "taskItem" | "decisionItem" => item_body(node, depth),
        "blockquote" => quote(blocks(content, false, depth)),
        "panel" => {
            let kind = attr_str(node, "panelType").unwrap_or("info");
            let mut lines = vec![format!("**{}:**", escape::text(&capitalise(kind)))];
            let body = blocks(content, false, depth);
            if !body.is_empty() {
                lines.push(String::new());
                lines.extend(body);
            }
            quote(lines)
        }
        "expand" | "nestedExpand" => {
            let title = attr_str(node, "title").map(str::trim).unwrap_or("");
            let mut lines = Vec::new();
            if !title.is_empty() {
                lines.push(format!("**{}**", escape::text(title)));
            }
            let body = blocks(content, false, depth);
            if !body.is_empty() && !lines.is_empty() {
                lines.push(String::new());
            }
            lines.extend(body);
            lines
        }
        "codeBlock" => code_block(node),
        "rule" => vec!["---".to_string()],
        "table" => table_md::table(content),
        "blockCard" | "embedCard" => {
            vec![escape::text(attr_str(node, "url").unwrap_or_default())]
        }
        "media" => vec![attachment(node)],
        _ if !content.is_empty() => blocks(content, false, depth),
        _ => {
            return paragraph_text(
                node.get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            );
        }
    };
    Some(Block {
        lines,
        kind: Kind::Other,
        can_interrupt: false,
    })
}

fn paragraph(content: &[Value]) -> Option<Block> {
    let text = inline_md::render(content, Mode::Paragraph);
    Some(Block {
        lines: text.lines().map(str::to_string).collect(),
        kind: Kind::Paragraph,
        can_interrupt: false,
    })
}

fn paragraph_text(text: String) -> Option<Block> {
    let mut out = String::new();
    escape::push_text(&mut out, text.trim(), true);
    Some(Block {
        lines: vec![out].into_iter().filter(|l| !l.is_empty()).collect(),
        kind: Kind::Paragraph,
        can_interrupt: false,
    })
}

fn heading(node: &Value) -> String {
    let level = node
        .get("attrs")
        .and_then(|a| a.get("level"))
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 6) as usize;
    let mut text = inline_md::render(children(node), Mode::Heading);
    // A trailing `#` run would be read as the heading's closing sequence.
    if text.ends_with('#') && !text.ends_with("\\#") {
        text.insert(text.len() - 1, '\\');
    }
    let hashes = "#".repeat(level);
    if text.is_empty() {
        hashes
    } else {
        format!("{hashes} {text}")
    }
}

/// Prefixes lines with `> `; an empty quote is a bare `>` so it stays one.
fn quote(lines: Vec<String>) -> Vec<String> {
    if lines.is_empty() {
        return vec![">".to_string()];
    }
    lines
        .into_iter()
        .map(|line| {
            if line.is_empty() {
                ">".to_string()
            } else {
                format!("> {line}")
            }
        })
        .collect()
}

fn code_block(node: &Value) -> Vec<String> {
    let code: String = children(node)
        .iter()
        .filter_map(|n| n.get("text").and_then(Value::as_str))
        .collect();
    let language: String = attr_str(node, "language")
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '`')
        .collect();
    let fence = "`".repeat(escape::longest_run(&code, '`').max(2) + 1);
    let mut lines = vec![format!("{fence}{language}")];
    if !code.is_empty() {
        lines.extend(code.replace("\r\n", "\n").split('\n').map(str::to_string));
    }
    lines.push(fence);
    lines
}

fn capitalise(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// All text under `node`, gathered without recursion.
fn plain_text(node: &Value) -> String {
    let mut parts = Vec::new();
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if let Some(text) = node.get("text").and_then(Value::as_str) {
            parts.push(text);
        }
        stack.extend(children(node).iter().rev());
    }
    parts.join(" ")
}
