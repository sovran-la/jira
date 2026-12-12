//! Malformed and unexpected ADF: never a panic, always readable output.

use serde_json::{Value, json};

use super::text;
use crate::adf::adf_to_markdown;

#[test]
fn test_malformed_documents_render_without_panicking() {
    let cases: Vec<(Value, &str)> = vec![
        (Value::Null, ""),
        (json!(true), ""),
        (json!(42), ""),
        (json!("a string"), ""),
        (json!({}), ""),
        (json!([]), ""),
        (json!({"type": "doc"}), ""),
        (json!({"type": "doc", "content": null}), ""),
        (json!({"type": "doc", "content": "not an array"}), ""),
        (json!({"type": "doc", "content": {"type": "paragraph"}}), ""),
        (
            json!({"type": "doc", "content": [null, 1, "x", [], {}]}),
            "",
        ),
        (
            json!({"type": 7, "content": [{"type": "paragraph", "content": [text("ok")]}]}),
            "ok",
        ),
        (
            json!({"type": "doc", "content": [{"type": "paragraph"}]}),
            "",
        ),
        (
            json!({"type": "doc", "content": [{"type": "paragraph", "content": "x"}]}),
            "",
        ),
        (
            json!({"type": "doc", "content": [{"type": "paragraph", "content": [null, 3, text("t")]}]}),
            "t",
        ),
        (
            json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text"}]}]}),
            "",
        ),
        (
            json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": 5}]}]}),
            "",
        ),
        (
            json!({"type": "doc", "content": [{"type": "paragraph", "content": [
                {"type": "text", "text": "m", "marks": "strong"},
                {"type": "text", "text": "n", "marks": [null, 1, {"type": "link"}, {"type": "link", "attrs": {"href": 3}}]},
            ]}]}),
            "mn",
        ),
        // Inline nodes straight in the doc become a paragraph.
        (
            json!({"type": "doc", "content": [text("loose"), {"type": "hardBreak"}, text("text")]}),
            "loose\\\ntext",
        ),
        // Blocks inside a paragraph render their text.
        (
            json!({"type": "doc", "content": [{"type": "paragraph", "content": [
                {"type": "paragraph", "content": [text("inner")]},
            ]}]}),
            "inner",
        ),
        // Lists holding things that are not list items.
        (
            json!([{"type": "bulletList", "content": [text("bare")]}]),
            "- bare",
        ),
        (
            json!([{"type": "bulletList", "content": [{"type": "paragraph", "content": [text("p")]}]}]),
            "- p",
        ),
        (json!([{"type": "bulletList"}]), ""),
        (
            json!([{"type": "orderedList", "attrs": {"order": "5"}, "content": [{"type": "listItem"}]}]),
            "1.",
        ),
        (
            json!([{"type": "orderedList", "attrs": {"order": -3}, "content": [{"type": "listItem"}]}]),
            "1.",
        ),
        (
            json!([{"type": "orderedList", "attrs": {"order": 99_999_999_999u64}, "content": [{"type": "listItem"}]}]),
            "999999999.",
        ),
        (
            json!([{"type": "heading", "attrs": {"level": "two"}, "content": [text("h")]}]),
            "# h",
        ),
        (
            json!([{"type": "heading", "attrs": {"level": 0}, "content": [text("h")]}]),
            "# h",
        ),
        (
            json!([{"type": "codeBlock", "content": [{"type": "hardBreak"}, text("x"), 4]}]),
            "```\nx\n```",
        ),
        (
            json!([{"type": "codeBlock", "attrs": {"language": 5}}]),
            "```\n```",
        ),
        (
            json!([{"type": "table", "content": [{"type": "tableRow"}, null, {"type": "tableRow", "content": "x"}]}]),
            "| |\n| --- |\n| |\n| |",
        ),
        (
            json!([{"type": "table", "content": [{"type": "tableRow", "content": [text("raw")]}]}]),
            "| raw |\n| --- |",
        ),
        (
            json!([{"type": "panel", "attrs": {"panelType": 3}}]),
            "> **Info:**",
        ),
        (json!([{"type": "status", "attrs": {"text": ["x"]}}]), "[]"),
        (
            json!([{"type": "mention", "attrs": {"text": null, "id": null}}]),
            "@unknown",
        ),
        (json!([{"type": "inlineCard", "attrs": {"url": 5}}]), ""),
        (
            json!([{"type": "date", "attrs": {"timestamp": 1.7e12}}]),
            "2023-11-14",
        ),
        (
            json!([{"type": "date", "attrs": {"timestamp": 1e300}}]),
            "292278994-08-17",
        ),
        (json!([{"type": "unknownLeaf"}]), ""),
        (
            json!([{"type": "unknownBlock", "content": [{"type": "paragraph", "content": [text("kept")]}]}]),
            "kept",
        ),
    ];
    for (doc, expected) in cases {
        assert_eq!(adf_to_markdown(&doc), expected, "{doc}");
    }
}

/// `{"type": kind, "content": [child]}`, built by moving `child` in. The
/// `json!` macro would serialise an interpolated value recursively, which is
/// exactly what these tests must not do.
fn wrap(kind: &str, child: Value) -> Value {
    let mut node = serde_json::Map::new();
    node.insert("type".to_string(), Value::String(kind.to_string()));
    node.insert("content".to_string(), Value::Array(vec![child]));
    Value::Object(node)
}

/// Builds nesting `depth` levels deep without recursion.
fn nested(kind: &str, depth: usize) -> Value {
    let mut node = json!({"type": "paragraph", "content": [{"type": "text", "text": "bottom"}]});
    for _ in 0..depth {
        node = match kind {
            "bulletList" => wrap("bulletList", wrap("listItem", node)),
            other => wrap(other, node),
        };
    }
    node
}

#[test]
fn test_hostile_nesting_is_bounded() {
    for kind in ["blockquote", "bulletList", "unknown", "panel", "tableCell"] {
        let doc = wrap("doc", nested(kind, 2_000));
        let markdown = adf_to_markdown(&doc);
        assert!(markdown.contains("bottom"), "{kind}: lost the text");
        // serde_json drops deep values recursively; leak to keep the test
        // about the converter.
        std::mem::forget(doc);
    }
    let mut inline = text("deep");
    for _ in 0..2_000 {
        inline = wrap("wrapper", inline);
    }
    let doc = Value::Array(vec![wrap("paragraph", inline)]);
    // Inline nesting past the cap is skipped rather than followed.
    assert_eq!(adf_to_markdown(&doc), "");
    std::mem::forget(doc);
}

#[test]
fn test_markdown_then_adf_survives_any_bytes() {
    // A crude fuzz over awkward characters: every pairing must convert both
    // ways without panicking and produce valid ADF.
    let pieces = [
        "*",
        "_",
        "`",
        "~",
        "[",
        "]",
        "(",
        ")",
        "<",
        ">",
        "|",
        "\\",
        "#",
        "-",
        "+",
        "=",
        "!",
        "&",
        "1.",
        "\n",
        "  \n",
        "\n\n",
        "ENG-1",
        "https://acme.atlassian.net/browse/OPS-2",
        " ",
        "é",
        "```",
        "> ",
        "- ",
        "| a |\n|---|\n",
        "漢字",
        "🙂",
        "\u{a0}",
        "<br>",
        "http://é",
    ];
    for a in pieces {
        for b in pieces {
            for c in ["", "x", "**", "`"] {
                let markdown = format!("{a}{c}{b}{c}{a}");
                let doc = crate::adf::markdown_to_adf(&markdown, super::SITE, &super::projects());
                super::assert_valid(&doc);
                let _ = adf_to_markdown(&doc);
            }
        }
    }
}
