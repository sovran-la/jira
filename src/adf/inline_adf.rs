//! Building and tidying the inline content of one ADF paragraph, heading or
//! table cell on the markdown → ADF side.
//!
//! The tidy pass is what makes markdown → ADF → markdown → ADF stable: text
//! nodes split by the parser are merged, smart links are found in the merged
//! text, and whitespace is moved to where markdown itself would keep it.

use serde_json::{Value, json};

use super::smart_links::{self, Piece, Site};

/// An open inline span while walking markdown events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Mark {
    Strong,
    Em,
    Strike,
    Link(String),
}

/// Removes the innermost open mark that `is` matches.
pub(super) fn pop_mark(marks: &mut Vec<Mark>, is: impl Fn(&Mark) -> bool) {
    if let Some(index) = marks.iter().rposition(is) {
        marks.remove(index);
    }
}

/// Marks that markdown expresses with delimiter runs, and that therefore
/// cannot start or end on whitespace.
const DELIMITED: [&str; 3] = ["strong", "em", "strike"];

/// A text node carrying `marks`, or `None` for empty text. With `code`, only
/// a link survives alongside it: ADF forbids `code` with any other mark.
/// Marks are emitted in one fixed order so equal formatting compares equal.
pub(super) fn text(text: &str, marks: &[Mark], code: bool) -> Option<Value> {
    if text.is_empty() {
        return None;
    }
    let has = |want: &Mark| marks.contains(want);
    let mut out = Vec::new();
    if !code {
        for (mark, name) in [
            (Mark::Strong, "strong"),
            (Mark::Em, "em"),
            (Mark::Strike, "strike"),
        ] {
            if has(&mark) {
                out.push(json!({"type": name}));
            }
        }
    } else {
        out.push(json!({"type": "code"}));
    }
    let link = marks.iter().rev().find_map(|m| match m {
        Mark::Link(href) => Some(href),
        _ => None,
    });
    if let Some(href) = link {
        out.push(json!({"type": "link", "attrs": {"href": href}}));
    }
    Some(text_node(text, out))
}

/// Tidies a container's inline children; see the module docs.
pub(super) fn tidy(nodes: Vec<Value>, site: Option<&Site>) -> Vec<Value> {
    let nodes = merge(nodes);
    let nodes = smart_link(nodes, site);
    let nodes = nodes.into_iter().flat_map(unpad_marks).collect();
    merge(trim_lines(nodes))
}

/// `nodes` with every text node bold, except code (ADF allows only `link`
/// beside `code`), then tidied again so whitespace leaves the new marks.
pub(super) fn embolden(nodes: Vec<Value>) -> Vec<Value> {
    let nodes = nodes
        .into_iter()
        .map(|mut node| {
            if text_of(&node).is_some() && !has_mark(&node, "code") && !has_mark(&node, "strong") {
                let mut marks = vec![json!({"type": "strong"})];
                marks.extend(marks_of(&node).iter().cloned());
                node["marks"] = Value::Array(marks);
            }
            node
        })
        .collect();
    tidy(nodes, None)
}

fn text_node(text: &str, marks: Vec<Value>) -> Value {
    if marks.is_empty() {
        json!({"type": "text", "text": text})
    } else {
        json!({"type": "text", "text": text, "marks": marks})
    }
}

fn text_of(node: &Value) -> Option<&str> {
    match node.get("type")?.as_str()? {
        "text" => node.get("text")?.as_str(),
        _ => None,
    }
}

fn marks_of(node: &Value) -> &[Value] {
    node.get("marks")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn has_mark(node: &Value, name: &str) -> bool {
    marks_of(node)
        .iter()
        .any(|m| m.get("type").and_then(Value::as_str) == Some(name))
}

fn is_hard_break(node: &Value) -> bool {
    node.get("type").and_then(Value::as_str) == Some("hardBreak")
}

/// Joins adjacent text nodes with identical marks and drops empty ones.
fn merge(nodes: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let Some(text) = text_of(&node) else {
            out.push(node);
            continue;
        };
        if text.is_empty() {
            continue;
        }
        if let Some(prev) = out.last_mut() {
            if let Some(joined) = text_of(prev)
                .filter(|_| marks_of(prev) == marks_of(&node))
                .map(|prev_text| format!("{prev_text}{text}"))
            {
                prev["text"] = Value::String(joined);
                continue;
            }
        }
        out.push(node);
    }
    out
}

/// Splits smart links out of text that is neither code nor already a link.
fn smart_link(nodes: Vec<Value>, site: Option<&Site>) -> Vec<Value> {
    let mut out = Vec::with_capacity(nodes.len());
    for (i, node) in nodes.iter().enumerate() {
        let scannable = !has_mark(node, "code") && !has_mark(node, "link");
        let Some(text) = text_of(node).filter(|_| scannable) else {
            out.push(node.clone());
            continue;
        };
        let before = i
            .checked_sub(1)
            .and_then(|p| text_of(&nodes[p]))
            .and_then(|t| t.chars().next_back());
        let after = nodes
            .get(i + 1)
            .and_then(text_of)
            .and_then(|t| t.chars().next());
        for piece in smart_links::split(text, site, before, after) {
            out.push(match piece {
                Piece::Text(part) => text_node(part, marks_of(node).to_vec()),
                Piece::Card(url) => json!({"type": "inlineCard", "attrs": {"url": url}}),
            });
        }
    }
    out
}

/// Moves leading and trailing whitespace out of strong/em/strike: markdown
/// delimiters cannot open before or close after whitespace, so `**a **`
/// has no way to say "bold a and a bold space".
fn unpad_marks(node: Value) -> Vec<Value> {
    let delimited = DELIMITED.iter().any(|m| has_mark(&node, m));
    let Some(text) = text_of(&node).filter(|_| delimited && !has_mark(&node, "code")) else {
        return vec![node];
    };
    let core = text.trim_matches(char::is_whitespace);
    if core.len() == text.len() {
        return vec![node];
    }
    let start = text.len() - text.trim_start_matches(char::is_whitespace).len();
    let lead = &text[..start];
    let trail = &text[start + core.len()..];
    let plain: Vec<Value> = marks_of(&node)
        .iter()
        .filter(|m| {
            let name = m.get("type").and_then(Value::as_str).unwrap_or("");
            !DELIMITED.contains(&name)
        })
        .cloned()
        .collect();
    let marks = marks_of(&node).to_vec();
    [(lead, &plain), (core, &marks), (trail, &plain)]
        .into_iter()
        .filter(|(part, _)| !part.is_empty())
        .map(|(part, marks)| text_node(part, marks.clone()))
        .collect()
}

/// Drops breaks at the very start or end, and spaces and tabs at the start
/// and end of each line, as a markdown paragraph would.
fn trim_lines(nodes: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(nodes.len());
    let mut line_start = true;
    for mut node in nodes {
        if is_hard_break(&node) {
            trim_trailing(&mut out);
            if !out.is_empty() {
                out.push(node);
            }
            line_start = true;
            continue;
        }
        if line_start && !has_mark(&node, "code") {
            if let Some(text) = text_of(&node) {
                let trimmed = text.trim_start_matches([' ', '\t']).to_string();
                if trimmed.is_empty() {
                    continue;
                }
                node["text"] = Value::String(trimmed);
            }
        }
        line_start = false;
        out.push(node);
    }
    trim_trailing(&mut out);
    while out.last().is_some_and(is_hard_break) {
        out.pop();
        trim_trailing(&mut out);
    }
    out
}

/// Trims spaces and tabs off the end of the last line in `out`.
fn trim_trailing(out: &mut Vec<Value>) {
    while let Some(last) = out.last_mut() {
        if has_mark(last, "code") {
            return;
        }
        let Some(text) = text_of(last) else { return };
        let trimmed = text.trim_end_matches([' ', '\t']);
        if !trimmed.is_empty() {
            last["text"] = Value::String(trimmed.to_string());
            return;
        }
        out.pop();
    }
}
