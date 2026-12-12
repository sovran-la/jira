//! Tests for the markdown ↔ ADF converter, plus the helpers they share: a
//! structural ADF checker, so every converted document is also checked
//! against the parts of the ADF schema that Jira enforces.

mod fixtures;
mod from_adf;
mod from_adf_extras;
mod malformed;
mod round_trip;
mod smart_links;
mod to_adf;
mod to_adf_inline;

use serde_json::{Value, json};

use super::{adf_to_markdown, markdown_to_adf};

pub(super) const SITE: &str = "https://acme.atlassian.net";

/// Markdown → ADF content (the doc's `content` array), checked for validity.
pub(super) fn to_content(markdown: &str) -> Value {
    let doc = markdown_to_adf(markdown, SITE);
    assert_valid(&doc);
    doc["content"].clone()
}

/// ADF → markdown for a list of block nodes.
pub(super) fn from_content(content: Value) -> String {
    adf_to_markdown(&json!({"type": "doc", "version": 1, "content": content}))
}

/// A paragraph holding `inline`.
pub(super) fn para(inline: Value) -> Value {
    json!({"type": "paragraph", "content": inline})
}

pub(super) fn text(text: &str) -> Value {
    json!({"type": "text", "text": text})
}

pub(super) fn marked(text: &str, marks: Value) -> Value {
    json!({"type": "text", "text": text, "marks": marks})
}

pub(super) fn card(key: &str) -> Value {
    json!({"type": "inlineCard", "attrs": {"url": format!("{SITE}/browse/{key}")}})
}

/// Asserts markdown → ADF → markdown → ADF gives the first ADF again, and
/// that the markdown is a fixed point after the first pass.
pub(super) fn assert_round_trip(markdown: &str) {
    let first = markdown_to_adf(markdown, SITE);
    assert_valid(&first);
    let rendered = adf_to_markdown(&first);
    let second = markdown_to_adf(&rendered, SITE);
    assert_eq!(
        first, second,
        "ADF changed on round trip\n--- markdown ---\n{markdown}\n--- rendered ---\n{rendered}"
    );
    let again = adf_to_markdown(&second);
    assert_eq!(
        rendered, again,
        "markdown is not a fixed point for:\n{markdown}"
    );
}

const INLINE_TYPES: [&str; 3] = ["text", "hardBreak", "inlineCard"];
const MARKS: [&str; 5] = ["strong", "em", "strike", "code", "link"];

/// Checks the ADF this crate writes against the schema rules Jira enforces:
/// a doc root, known block nesting, inline-only paragraphs, non-empty list
/// items, `code` combined with nothing but `link`, and required attrs.
pub(super) fn assert_valid(doc: &Value) {
    assert_eq!(doc["type"], "doc", "{doc}");
    assert_eq!(doc["version"], 1, "{doc}");
    let content = doc["content"].as_array().expect("doc content is an array");
    for node in content {
        check_block(node);
    }
}

fn check_block(node: &Value) {
    let kind = node["type"].as_str().unwrap_or_default();
    let content = || {
        node["content"]
            .as_array()
            .expect("content array")
            .as_slice()
    };
    match kind {
        "paragraph" | "heading" => content().iter().for_each(check_inline),
        "bulletList" | "orderedList" => {
            assert!(!content().is_empty(), "empty list: {node}");
            for item in content() {
                assert_eq!(item["type"], "listItem", "{node}");
                assert!(!item["content"].as_array().unwrap().is_empty(), "{item}");
                item["content"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .for_each(check_block);
            }
        }
        "blockquote" => {
            assert!(!content().is_empty(), "{node}");
            content().iter().for_each(check_block);
        }
        "codeBlock" => {
            for child in content() {
                assert_eq!(child["type"], "text", "{node}");
                assert!(child.get("marks").is_none(), "marks in code: {node}");
            }
        }
        "rule" => assert!(node.get("content").is_none(), "{node}"),
        "table" => {
            for row in content() {
                assert_eq!(row["type"], "tableRow", "{node}");
                for cell in row["content"].as_array().unwrap() {
                    let cell_type = cell["type"].as_str().unwrap();
                    assert!(matches!(cell_type, "tableHeader" | "tableCell"), "{cell}");
                    for block in cell["content"].as_array().unwrap() {
                        assert_eq!(block["type"], "paragraph", "{cell}");
                        check_block(block);
                    }
                }
            }
        }
        other => panic!("unexpected block {other}: {node}"),
    }
    if kind == "heading" {
        let level = node["attrs"]["level"].as_u64().unwrap();
        assert!((1..=6).contains(&level), "{node}");
    }
    if kind == "orderedList" {
        assert!(node["attrs"]["order"].is_u64(), "{node}");
    }
}

fn check_inline(node: &Value) {
    let kind = node["type"].as_str().unwrap_or_default();
    assert!(INLINE_TYPES.contains(&kind), "unexpected inline {node}");
    match kind {
        "text" => {
            assert!(!node["text"].as_str().unwrap().is_empty(), "empty text");
            let marks: Vec<&str> = node
                .get("marks")
                .map(|m| {
                    m.as_array()
                        .unwrap()
                        .iter()
                        .map(|m| m["type"].as_str().unwrap())
                        .collect()
                })
                .unwrap_or_default();
            assert!(
                node.get("marks").is_none() || !marks.is_empty(),
                "empty marks: {node}"
            );
            for mark in &marks {
                assert!(MARKS.contains(mark), "unknown mark {mark}: {node}");
            }
            if marks.contains(&"code") {
                assert!(
                    marks.iter().all(|m| matches!(*m, "code" | "link")),
                    "code with {marks:?}"
                );
            }
            let mut sorted = marks.clone();
            sorted.dedup();
            assert_eq!(sorted.len(), marks.len(), "duplicate marks: {node}");
        }
        "inlineCard" => assert!(node["attrs"]["url"].is_string(), "{node}"),
        _ => {}
    }
}
