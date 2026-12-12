//! ADF tables → GFM tables.
//!
//! GFM needs a header row, so the first ADF row is the header whatever its
//! cell types. A GFM cell is one line of inline content, so a cell's blocks
//! are joined with `<br>` (which markdown → ADF reads back as a hard break).
//! Merged cells (colspan/rowspan) lose their span; short rows are padded.

use serde_json::Value;

use super::inline_md::{self, Mode};
use super::{children, escape, node_type};

/// Cell content deeper than this is not followed.
const MAX_DEPTH: usize = 16;

pub(super) fn table(rows: &[Value]) -> Vec<String> {
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            children(row)
                .iter()
                .map(|cell| cell_text(cell, 0))
                .collect()
        })
        .collect();
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    if rows.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::with_capacity(rows.len() + 1);
    for (i, row) in rows.iter().enumerate() {
        let cells: Vec<&str> = (0..columns)
            .map(|c| row.get(c).map_or("", String::as_str))
            .collect();
        lines.push(row_line(&cells));
        if i == 0 {
            lines.push(row_line(&vec!["---"; columns]));
        }
    }
    lines
}

fn row_line(cells: &[&str]) -> String {
    let mut line = String::from("|");
    for cell in cells {
        line.push(' ');
        line.push_str(cell);
        if !cell.is_empty() {
            line.push(' ');
        }
        line.push('|');
    }
    line
}

/// A cell (or any block in one) as a single line of markdown.
fn cell_text(node: &Value, depth: usize) -> String {
    if depth > MAX_DEPTH {
        return String::new();
    }
    match node_type(node) {
        "paragraph" | "heading" | "mediaSingle" | "mediaGroup" => {
            inline_md::render(children(node), Mode::Cell)
        }
        "codeBlock" => {
            let code: String = children(node)
                .iter()
                .filter_map(|n| n.get("text").and_then(Value::as_str))
                .collect();
            if code.is_empty() {
                String::new()
            } else {
                escape::code_span(&code, true)
            }
        }
        "listItem" | "taskItem" | "decisionItem" => {
            let body = join(children(node), depth);
            if body.is_empty() {
                body
            } else {
                format!("- {body}")
            }
        }
        "rule" => "---".to_string(),
        _ if node.get("content").is_some() => join(children(node), depth),
        _ => inline_md::render(std::slice::from_ref(node), Mode::Cell),
    }
}

/// Children joined with `<br>`; runs of inline nodes stay on one line.
fn join(nodes: &[Value], depth: usize) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        let inline = nodes[i..]
            .iter()
            .take_while(|n| n.get("content").is_none() && !is_block_leaf(n))
            .count();
        let part = if inline > 0 {
            let run = &nodes[i..i + inline];
            i += inline;
            inline_md::render(run, Mode::Cell)
        } else {
            i += 1;
            cell_text(&nodes[i - 1], depth + 1)
        };
        if !part.is_empty() {
            parts.push(part);
        }
    }
    parts.join("<br>")
}

fn is_block_leaf(node: &Value) -> bool {
    matches!(node_type(node), "rule" | "codeBlock")
}
