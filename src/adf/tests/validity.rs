//! A strict ADF checker for what markdown → ADF writes, encoding the content
//! rules of the published schema (`@atlaskit/adf-schema`, `full.json`) for
//! every node type this crate emits:
//!
//! - which block types each container may hold (`doc`, `blockquote`,
//!   `listItem`, `tableCell`/`tableHeader`) and the minimum counts;
//! - lists hold only `listItem`s, tables only `tableRow`s, rows only cells;
//! - paragraphs and headings hold only inline nodes, code blocks only
//!   unmarked text;
//! - text is non-empty and its marks are known, unique, and `code` appears
//!   with nothing but `link`;
//! - every node carries only the keys and attrs the schema allows
//!   (`additionalProperties: false`), with required attrs present.
//!
//! Types the converter never writes (panels, media, extensions, ...) are
//! rejected outright, so a new output shape has to be added here on purpose.

use serde_json::Value;

/// `doc` content: every top-level block the converter writes is allowed.
const DOC: &[&str] = &[
    "paragraph",
    "heading",
    "bulletList",
    "orderedList",
    "blockquote",
    "codeBlock",
    "rule",
    "table",
];
/// `blockquote_node.content`: no headings, rules, tables or quotes.
const BLOCKQUOTE: &[&str] = &["paragraph", "bulletList", "orderedList", "codeBlock"];
/// `listItem_node.content`: no headings, rules, tables or quotes.
const LIST_ITEM: &[&str] = &["paragraph", "bulletList", "orderedList", "codeBlock"];
/// `table_cell_content`: broad, but never a table.
const CELL: &[&str] = &[
    "paragraph",
    "heading",
    "bulletList",
    "orderedList",
    "blockquote",
    "codeBlock",
    "rule",
];
const INLINE: &[&str] = &["text", "hardBreak", "inlineCard"];
const MARKS: &[&str] = &["strong", "em", "strike", "code", "link"];

/// Asserts `doc` is a document the ADF schema accepts; see the module docs.
pub(in crate::adf) fn assert_valid(doc: &Value) {
    if let Err(problem) = check_doc(doc) {
        panic!("invalid ADF: {problem}\n{doc:#}");
    }
}

/// The first rule `doc` breaks, if any.
pub(in crate::adf) fn check_doc(doc: &Value) -> Result<(), String> {
    keys(doc, &["type", "version", "content"])?;
    expect(doc["type"] == "doc", "root is not a doc", doc)?;
    expect(doc["version"] == 1, "doc version is not 1", doc)?;
    blocks(doc, DOC, 0)
}

/// Checks `parent.content` holds at least `min` blocks, all of `allowed`.
fn blocks(parent: &Value, allowed: &[&str], min: usize) -> Result<(), String> {
    let content = content(parent)?;
    expect(content.len() >= min, "too few children", parent)?;
    for node in content {
        let child = kind(node);
        if !allowed.contains(&child) {
            return Err(format!(
                "{child:?} not allowed in {:?}: {node}",
                kind(parent)
            ));
        }
        block(node)?;
    }
    Ok(())
}

fn block(node: &Value) -> Result<(), String> {
    match kind(node) {
        "paragraph" => {
            keys(node, &["type", "content"])?;
            inlines(node)
        }
        "heading" => {
            keys(node, &["type", "attrs", "content"])?;
            attrs(node, &["level"])?;
            let level = node["attrs"]["level"].as_u64();
            expect(
                level.is_some_and(|l| (1..=6).contains(&l)),
                "bad level",
                node,
            )?;
            inlines(node)
        }
        "bulletList" => {
            keys(node, &["type", "content"])?;
            items(node)
        }
        "orderedList" => {
            keys(node, &["type", "attrs", "content"])?;
            attrs(node, &["order"])?;
            expect(node["attrs"]["order"].is_u64(), "bad order", node)?;
            items(node)
        }
        "blockquote" => {
            keys(node, &["type", "content"])?;
            blocks(node, BLOCKQUOTE, 1)
        }
        "codeBlock" => {
            keys(node, &["type", "attrs", "content"])?;
            if node.get("attrs").is_some() {
                attrs(node, &["language"])?;
                expect(node["attrs"]["language"].is_string(), "bad language", node)?;
            }
            for child in content(node)? {
                keys(child, &["type", "text"])?;
                expect(child["type"] == "text", "non-text in code", node)?;
                non_empty_text(child)?;
            }
            Ok(())
        }
        "rule" => keys(node, &["type"]),
        "table" => {
            keys(node, &["type", "content"])?;
            let rows = content(node)?;
            expect(!rows.is_empty(), "table without rows", node)?;
            for row in rows {
                keys(row, &["type", "content"])?;
                expect(row["type"] == "tableRow", "non-row in table", row)?;
                for cell in content(row)? {
                    keys(cell, &["type", "content"])?;
                    let cell_kind = kind(cell);
                    expect(
                        matches!(cell_kind, "tableCell" | "tableHeader"),
                        "non-cell in row",
                        cell,
                    )?;
                    blocks(cell, CELL, 1)?;
                }
            }
            Ok(())
        }
        other => Err(format!("unexpected block {other:?}: {node}")),
    }
}

/// A list's items: at least one, each a non-empty `listItem`.
fn items(list: &Value) -> Result<(), String> {
    let items = content(list)?;
    expect(!items.is_empty(), "empty list", list)?;
    for item in items {
        keys(item, &["type", "content"])?;
        expect(item["type"] == "listItem", "non-item in list", item)?;
        blocks(item, LIST_ITEM, 1)?;
    }
    Ok(())
}

/// Paragraph and heading content: inline nodes only (content may be absent).
fn inlines(parent: &Value) -> Result<(), String> {
    if parent.get("content").is_none() {
        return Ok(());
    }
    for node in content(parent)? {
        let kind = kind(node);
        if !INLINE.contains(&kind) {
            return Err(format!("{kind:?} is not inline: {parent}"));
        }
        match kind {
            "text" => text(node)?,
            "hardBreak" => keys(node, &["type"])?,
            _ => {
                keys(node, &["type", "attrs"])?;
                attrs(node, &["url"])?;
                expect(node["attrs"]["url"].is_string(), "card without url", node)?;
            }
        }
    }
    Ok(())
}

fn text(node: &Value) -> Result<(), String> {
    keys(node, &["type", "text", "marks"])?;
    non_empty_text(node)?;
    let Some(marks) = node.get("marks") else {
        return Ok(());
    };
    let marks = marks
        .as_array()
        .ok_or(format!("marks not an array: {node}"))?;
    expect(!marks.is_empty(), "empty marks", node)?;
    let mut names = Vec::new();
    for mark in marks {
        let name = kind(mark);
        expect(MARKS.contains(&name), "unknown mark", node)?;
        expect(!names.contains(&name), "duplicate mark", node)?;
        if name == "link" {
            keys(mark, &["type", "attrs"])?;
            attrs(mark, &["href"])?;
            expect(mark["attrs"]["href"].is_string(), "link without href", node)?;
        } else {
            keys(mark, &["type"])?;
        }
        names.push(name);
    }
    if names.contains(&"code") {
        expect(
            names.iter().all(|m| matches!(*m, "code" | "link")),
            "code combined with a mark other than link",
            node,
        )?;
    }
    Ok(())
}

fn non_empty_text(node: &Value) -> Result<(), String> {
    let text = node["text"].as_str().unwrap_or_default();
    expect(!text.is_empty(), "empty or missing text", node)
}

fn content(node: &Value) -> Result<&Vec<Value>, String> {
    node["content"]
        .as_array()
        .ok_or_else(|| format!("content is not an array: {node}"))
}

fn kind(node: &Value) -> &str {
    node["type"].as_str().unwrap_or_default()
}

/// `additionalProperties: false`: `node` has no keys beyond `allowed`.
fn keys(node: &Value, allowed: &[&str]) -> Result<(), String> {
    let object = node
        .as_object()
        .ok_or_else(|| format!("not an object: {node}"))?;
    match object.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(key) => Err(format!("unexpected key {key:?}: {node}")),
        None => Ok(()),
    }
}

/// `node.attrs` is an object holding exactly the `required` keys.
fn attrs(node: &Value, required: &[&str]) -> Result<(), String> {
    let attrs = &node["attrs"];
    expect(attrs.is_object(), "missing attr", node)?;
    keys(attrs, required)?;
    for key in required {
        expect(attrs.get(*key).is_some(), "missing attr", node)?;
    }
    Ok(())
}

fn expect(ok: bool, problem: &str, node: &Value) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("{problem}: {node}"))
    }
}
