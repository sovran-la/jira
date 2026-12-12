//! ADF → markdown for nodes markdown has no syntax for: rendered readably,
//! never dropped.

use serde_json::{Value, json};

use super::{from_content, para, text};
use crate::adf::inline_items::iso_date;

fn inline(node: Value) -> String {
    from_content(json!([para(json!([text("x "), node, text(" y")]))]))
}

#[test]
fn test_inline_nodes() {
    let cases: Vec<(Value, &str)> = vec![
        (
            json!({"type": "mention", "attrs": {"id": "5b10", "text": "@Ada Lovelace"}}),
            "x @Ada Lovelace y",
        ),
        (
            json!({"type": "mention", "attrs": {"id": "5b10", "text": "Ada"}}),
            "x @Ada y",
        ),
        (
            json!({"type": "mention", "attrs": {"id": "5b10"}}),
            "x @5b10 y",
        ),
        (json!({"type": "mention"}), "x @unknown y"),
        (
            json!({"type": "mention", "attrs": {"text": "@a_b*"}}),
            "x @a_b\\* y",
        ),
        (
            json!({"type": "emoji", "attrs": {"shortName": ":smile:", "text": "😄"}}),
            "x 😄 y",
        ),
        (
            json!({"type": "emoji", "attrs": {"shortName": ":custom:"}}),
            "x :custom: y",
        ),
        (json!({"type": "emoji"}), "x  y"),
        (
            json!({"type": "status", "attrs": {"text": "In progress", "color": "blue"}}),
            "x [IN PROGRESS] y",
        ),
        (json!({"type": "status"}), "x [] y"),
        (
            json!({"type": "date", "attrs": {"timestamp": "1700000000000"}}),
            "x 2023-11-14 y",
        ),
        (
            json!({"type": "date", "attrs": {"timestamp": 0}}),
            "x 1970-01-01 y",
        ),
        (
            json!({"type": "date", "attrs": {"timestamp": "soon"}}),
            "x soon y",
        ),
        (json!({"type": "date"}), "x [date] y"),
        (
            json!({"type": "mediaInline", "attrs": {"id": "abc", "type": "file", "collection": "c"}}),
            "x [attachment: abc] y",
        ),
        (
            json!({"type": "placeholder", "attrs": {"text": "Type here"}}),
            "x  y",
        ),
        (
            json!({"type": "inlineExtension", "attrs": {"extensionKey": "k"}}),
            "x  y",
        ),
        (json!({"type": "futureInline", "text": "kept"}), "x kept y"),
        (
            json!({"type": "futureInline", "content": [text("inner")]}),
            "x inner y",
        ),
    ];
    for (node, expected) in cases {
        assert_eq!(inline(node.clone()), expected, "{node}");
    }
}

#[test]
fn test_iso_dates() {
    assert_eq!(iso_date(0), "1970-01-01");
    assert_eq!(iso_date(86_399_999), "1970-01-01");
    assert_eq!(iso_date(-1), "1969-12-31");
    assert_eq!(iso_date(951_782_400_000), "2000-02-29");
    assert_eq!(iso_date(1_709_164_800_000), "2024-02-29");
    assert_eq!(iso_date(1_735_603_200_000), "2024-12-31");
    // Absurd values do not panic.
    let _ = iso_date(i64::MAX);
    let _ = iso_date(i64::MIN);
}

#[test]
fn test_media() {
    let media = |attrs: Value| json!({"type": "media", "attrs": attrs});
    let cases: Vec<(Value, &str)> = vec![
        (
            json!([{"type": "mediaSingle", "attrs": {"layout": "center"}, "content": [
                media(json!({"id": "f00", "type": "file", "collection": "", "alt": "screenshot.png"})),
            ]}]),
            "[attachment: screenshot.png]",
        ),
        (
            json!([{"type": "mediaSingle", "content": [
                media(json!({"id": "f00", "type": "file", "collection": ""})),
                {"type": "caption", "content": [text("The caption")]},
            ]}]),
            "[attachment: f00] The caption",
        ),
        (
            json!([{"type": "mediaGroup", "content": [
                media(json!({"id": "1", "type": "file", "__fileName": "a.log"})),
                media(json!({"id": "2", "type": "file"})),
                media(json!({"type": "external", "url": "https://e.com/i.png"})),
            ]}]),
            "[attachment: a.log] [attachment: 2] [attachment: https://e.com/i.png]",
        ),
        (json!([media(json!({}))]), "[attachment: file]"),
        (json!([{"type": "mediaSingle"}]), ""),
    ];
    for (content, expected) in cases {
        assert_eq!(from_content(content.clone()), expected, "{content}");
    }
}

#[test]
fn test_container_nodes() {
    let p = |s: &str| para(json!([text(s)]));
    let cases: Vec<(Value, &str)> = vec![
        (
            json!([{"type": "panel", "attrs": {"panelType": "warning"}, "content": [p("Careful")]}]),
            "> **Warning:**\n>\n> Careful",
        ),
        (
            json!([{"type": "panel", "content": [p("a"), p("b")]}]),
            "> **Info:**\n>\n> a\n>\n> b",
        ),
        (
            json!([{"type": "panel", "attrs": {"panelType": "note"}}]),
            "> **Note:**",
        ),
        (
            json!([{"type": "expand", "attrs": {"title": "Details"}, "content": [p("hidden")]}]),
            "**Details**\n\nhidden",
        ),
        (
            json!([{"type": "nestedExpand", "attrs": {"title": ""}, "content": [p("hidden")]}]),
            "hidden",
        ),
        (
            json!([{"type": "expand", "attrs": {"title": "*T*"}}]),
            "**\\*T\\***",
        ),
        (
            json!([{"type": "taskList", "attrs": {"localId": "l"}, "content": [
                {"type": "taskItem", "attrs": {"localId": "1", "state": "TODO"}, "content": [text("write tests")]},
                {"type": "taskItem", "attrs": {"localId": "2", "state": "DONE"}, "content": [text("ship")]},
                {"type": "taskList", "content": [
                    {"type": "taskItem", "attrs": {"state": "TODO"}, "content": [text("nested")]},
                ]},
                {"type": "taskItem", "attrs": {"state": "TODO"}},
            ]}]),
            "- [ ] write tests\n- [x] ship\n- - [ ] nested\n- [ ]",
        ),
        (
            json!([{"type": "decisionList", "content": [
                {"type": "decisionItem", "attrs": {"state": "DECIDED"}, "content": [text("Use rustls")]},
            ]}]),
            "- Decision: Use rustls",
        ),
        (
            json!([{"type": "blockCard", "attrs": {"url": "https://e.com/doc_1"}}]),
            "https://e.com/doc_1",
        ),
        (
            json!([{"type": "embedCard", "attrs": {"url": "https://e.com/v", "layout": "wide"}}]),
            "https://e.com/v",
        ),
        (json!([{"type": "blockCard"}]), ""),
        (
            json!([{"type": "bodiedExtension", "attrs": {"extensionKey": "k"}, "content": [p("inside")]}]),
            "inside",
        ),
        (
            json!([{"type": "extension", "attrs": {"extensionKey": "k"}}]),
            "",
        ),
        (
            json!([{"type": "layoutSection", "content": [
                {"type": "layoutColumn", "attrs": {"width": 50}, "content": [p("left")]},
                {"type": "layoutColumn", "attrs": {"width": 50}, "content": [p("right")]},
            ]}]),
            "left\n\nright",
        ),
        (
            json!([{"type": "futureBlock", "text": "leaf text"}]),
            "leaf text",
        ),
    ];
    for (content, expected) in cases {
        assert_eq!(from_content(content.clone()), expected, "{content}");
    }
}
