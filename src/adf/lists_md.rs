//! ADF lists → markdown: bullet, ordered, task and decision lists.

use serde_json::Value;

use super::from_adf::{Block, Kind, blocks};
use super::{attr_str, children, node_type};

pub(super) fn list(items: &[Value], start: Option<u64>, alternate: bool, depth: usize) -> Block {
    let mut lines = Vec::new();
    let mut number = start.unwrap_or(1);
    let mut first_item_empty = true;
    for (index, item) in items.iter().enumerate() {
        let body = item_body(item, depth);
        let marker = match start {
            Some(_) => format!("{number}{}", if alternate { ')' } else { '.' }),
            None => (if alternate { "*" } else { "-" }).to_string(),
        };
        if index == 0 {
            first_item_empty = body.iter().all(String::is_empty);
        }
        let indent = " ".repeat(marker.len() + 1);
        let mut body = body.into_iter();
        match body.next().filter(|first| !first.is_empty()) {
            Some(first) => lines.push(format!("{marker} {first}")),
            None => lines.push(marker),
        }
        lines.extend(body.map(|line| {
            if line.is_empty() {
                line
            } else {
                format!("{indent}{line}")
            }
        }));
        number = number.saturating_add(1);
    }
    let kind = if start.is_some() {
        Kind::OrderedList
    } else {
        Kind::BulletList
    };
    Block {
        lines,
        kind,
        can_interrupt: !first_item_empty && start.is_none_or(|s| s == 1),
    }
}

/// A list item's content. Task and decision items hold inline content with
/// a state; a stray non-item node in a list renders as an item of its own.
pub(super) fn item_body(item: &Value, depth: usize) -> Vec<String> {
    match node_type(item) {
        "listItem" => blocks(children(item), true, depth),
        "taskItem" => {
            let done = attr_str(item, "state") == Some("DONE");
            prefixed(if done { "[x] " } else { "[ ] " }, item, depth)
        }
        "decisionItem" => prefixed("Decision: ", item, depth),
        _ => blocks(std::slice::from_ref(item), true, depth),
    }
}

fn prefixed(prefix: &str, item: &Value, depth: usize) -> Vec<String> {
    let mut lines = blocks(children(item), true, depth);
    match lines.first_mut() {
        Some(first) if !first.is_empty() => first.insert_str(0, prefix),
        _ => lines.insert(0, prefix.trim_end().to_string()),
    }
    lines
}
