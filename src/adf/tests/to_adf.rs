//! Markdown → ADF, block level: one table entry per construct and nesting.

use serde_json::{Value, json};

use super::{card, para, text, to_content};
use crate::adf::markdown_to_adf;

fn item(blocks: Value) -> Value {
    json!({"type": "listItem", "content": blocks})
}

fn item_text(s: &str) -> Value {
    item(json!([para(json!([text(s)]))]))
}

fn bullets(items: Value) -> Value {
    json!({"type": "bulletList", "content": items})
}

fn ordered(order: u64, items: Value) -> Value {
    json!({"type": "orderedList", "attrs": {"order": order}, "content": items})
}

fn quote(blocks: Value) -> Value {
    json!({"type": "blockquote", "content": blocks})
}

fn code(language: Option<&str>, body: &str) -> Value {
    let content = if body.is_empty() {
        json!([])
    } else {
        json!([text(body)])
    };
    match language {
        Some(language) => {
            json!({"type": "codeBlock", "attrs": {"language": language}, "content": content})
        }
        None => json!({"type": "codeBlock", "content": content}),
    }
}

fn heading(level: u8, inline: Value) -> Value {
    json!({"type": "heading", "attrs": {"level": level}, "content": inline})
}

fn cell(kind: &str, inline: Value) -> Value {
    json!({"type": kind, "content": [para(inline)]})
}

fn row(cells: Value) -> Value {
    json!({"type": "tableRow", "content": cells})
}

#[test]
fn test_empty_markdown_is_a_valid_empty_doc() {
    for markdown in ["", "\n\n", "   ", "<!-- -->\n"] {
        let doc = markdown_to_adf(markdown, super::SITE, &super::projects());
        let content = &doc["content"];
        let expected = if markdown.contains("<!--") {
            json!([para(json!([text("<!-- -->")]))])
        } else {
            json!([])
        };
        assert_eq!(content, &expected, "{markdown:?}");
        assert_eq!(doc["type"], "doc");
        assert_eq!(doc["version"], 1);
    }
}

#[test]
fn test_blocks() {
    let cases: Vec<(&str, Value)> = vec![
        ("plain", json!([para(json!([text("plain")]))])),
        (
            "a\n\nb",
            json!([para(json!([text("a")])), para(json!([text("b")]))]),
        ),
        ("# H1", json!([heading(1, json!([text("H1")]))])),
        ("###### H6", json!([heading(6, json!([text("H6")]))])),
        ("Title\n---", json!([heading(2, json!([text("Title")]))])),
        ("#", json!([heading(1, json!([]))])),
        // A setext heading can hold a hard break; a heading is one line in
        // markdown, so the break becomes a space.
        ("a\\\nb\n===", json!([heading(1, json!([text("a b")]))])),
        ("---", json!([{"type": "rule"}])),
        ("* * *", json!([{"type": "rule"}])),
        ("```\nx\n```", json!([code(None, "x")])),
        (
            "```rust\nfn f() {}\n```",
            json!([code(Some("rust"), "fn f() {}")]),
        ),
        ("```py title=x\ny\n```", json!([code(Some("py"), "y")])),
        ("```\n```", json!([code(None, "")])),
        ("```\na\n\nb\n```", json!([code(None, "a\n\nb")])),
        (
            "    indented\n    code",
            json!([code(None, "indented\ncode")]),
        ),
        (
            "~~~\n*not emphasis* ENG-1\n~~~",
            json!([code(None, "*not emphasis* ENG-1")]),
        ),
        ("> q", json!([quote(json!([para(json!([text("q")]))]))])),
        (">", json!([quote(json!([para(json!([]))]))])),
        (
            // ADF quotes cannot nest; see `nesting.rs`.
            "> > deep",
            json!([quote(json!([para(json!([text("deep")]))]))]),
        ),
        (
            "> ```\n> c\n> ```",
            json!([quote(json!([code(None, "c")]))]),
        ),
        (
            "> - a",
            json!([quote(json!([bullets(json!([item_text("a")]))]))]),
        ),
        (
            "- a\n- b",
            json!([bullets(json!([item_text("a"), item_text("b")]))]),
        ),
        ("+ plus", json!([bullets(json!([item_text("plus")]))])),
        (
            "1. a\n2. b",
            json!([ordered(1, json!([item_text("a"), item_text("b")]))]),
        ),
        ("7) seven", json!([ordered(7, json!([item_text("seven")]))])),
        (
            "-",
            json!([bullets(json!([item(json!([para(json!([]))]))]))]),
        ),
        (
            "- a\n  - b\n    1. c",
            json!([bullets(json!([item(json!([
                para(json!([text("a")])),
                bullets(json!([item(json!([
                    para(json!([text("b")])),
                    ordered(1, json!([item_text("c")])),
                ]))])),
            ]))]))]),
        ),
        (
            "- a\n\n  ```sh\n  ls\n  ```",
            json!([bullets(json!([item(json!([
                para(json!([text("a")])),
                code(Some("sh"), "ls"),
            ]))]))]),
        ),
        (
            // A list item cannot hold a quote; its content is kept.
            "- > quoted item",
            json!([bullets(json!([item_text("quoted item")]))]),
        ),
        (
            "1. a\n\n   para two",
            json!([ordered(
                1,
                json!([item(json!([
                    para(json!([text("a")])),
                    para(json!([text("para two")])),
                ]))])
            )]),
        ),
        // Raw HTML is kept as literal text.
        (
            "<div>\nhi\n</div>",
            json!([para(json!([
                text("<div>"), {"type": "hardBreak"}, text("hi"), {"type": "hardBreak"}, text("</div>"),
            ]))]),
        ),
    ];
    for (markdown, expected) in cases {
        assert_eq!(to_content(markdown), expected, "{markdown:?}");
    }
}

#[test]
fn test_tables() {
    let content = to_content("| H1 | H2 |\n|---|:-:|\n| a | ENG-1 |\n| only |");
    let expected = json!([{"type": "table", "content": [
        row(json!([cell("tableHeader", json!([text("H1")])), cell("tableHeader", json!([text("H2")]))])),
        row(json!([cell("tableCell", json!([text("a")])), cell("tableCell", json!([card("ENG-1")]))])),
        row(json!([cell("tableCell", json!([text("only")])), cell("tableCell", json!([]))])),
    ]}]);
    assert_eq!(content, expected);
}

#[test]
fn test_marks_inside_table_cells() {
    let content =
        to_content("| a |\n|---|\n| **b** *i* ~~s~~ `c\\|d` [l](https://example.com) x<br>y |");
    let cell_content = &content[0]["content"][1]["content"][0]["content"][0]["content"];
    let expected = json!([
        super::marked("b", json!([{"type": "strong"}])),
        text(" "),
        super::marked("i", json!([{"type": "em"}])),
        text(" "),
        super::marked("s", json!([{"type": "strike"}])),
        text(" "),
        super::marked("c|d", json!([{"type": "code"}])),
        text(" "),
        super::marked("l", json!([{"type": "link", "attrs": {"href": "https://example.com"}}])),
        text(" x"),
        {"type": "hardBreak"},
        text("y"),
    ]);
    assert_eq!(cell_content, &expected);
}

#[test]
fn test_table_in_list_and_quote_becomes_row_paragraphs() {
    let content = to_content("- | a |\n  |---|\n  | b |\n\n> | c |\n> |---|");
    let strong = json!([{"type": "strong"}]);
    assert_eq!(
        content,
        json!([
            bullets(json!([item(json!([
                para(json!([super::marked("a", strong.clone())])),
                para(json!([text("b")])),
            ]))])),
            quote(json!([para(json!([super::marked("c", strong)]))])),
        ])
    );
}

#[test]
fn test_deep_quotes_are_flattened_not_dropped() {
    let markdown = format!("{} bottom", ">".repeat(100));
    let content = to_content(&markdown);
    assert_eq!(
        content,
        json!([quote(json!([para(json!([text("bottom")]))]))])
    );
}

#[test]
fn test_items_past_the_cap_keep_their_text() {
    let mut markdown = String::new();
    for depth in 0..40 {
        markdown.push_str(&"  ".repeat(depth));
        markdown.push_str(&format!("- level{depth}\n"));
    }
    let doc = markdown_to_adf(&markdown, super::SITE, &super::projects());
    super::assert_valid(&doc);
    let rendered = crate::adf::adf_to_markdown(&doc);
    for depth in 0..40 {
        assert!(
            rendered.contains(&format!("level{depth}")),
            "lost level{depth}"
        );
    }
}

#[test]
fn test_footnote_and_task_syntax_stay_text() {
    // Footnotes and task lists are not enabled; they are plain text.
    assert_eq!(to_content("a[^1]"), json!([para(json!([text("a[^1]")]))]));
    assert_eq!(
        to_content("- [ ] todo"),
        json!([bullets(json!([item_text("[ ] todo")]))])
    );
}

#[test]
fn test_weird_markdown_does_not_panic() {
    let inputs = [
        "*".repeat(5000),
        "[".repeat(3000) + &"]".repeat(3000),
        "`".repeat(1000),
        "| a |\n|---|\n".repeat(200),
        "- ".repeat(2000),
        "> ".repeat(2000) + "x",
        "1. ".repeat(500),
        "\u{0}\u{feff}\r\n\t\u{2028}é漢字🙂".to_string(),
        "<".repeat(100) + "https://acme.atlassian.net/browse/ENG-1" + &">".repeat(100),
        "ENG-".repeat(500) + "1",
        "https://".repeat(300),
        "![a](".repeat(300),
    ];
    for input in &inputs {
        let doc = markdown_to_adf(input, super::SITE, &super::projects());
        super::assert_valid(&doc);
        let _ = crate::adf::adf_to_markdown(&doc);
    }
}
