//! Blocks ADF does not allow inside a block quote or list item are rewritten
//! into ones it does (see `adf/nesting.rs`), and no text is lost.

use serde_json::{Value, json};

use super::{assert_round_trip, card, from_content, marked, para, text, to_content};

fn quote(blocks: Value) -> Value {
    json!({"type": "blockquote", "content": blocks})
}

fn bullets(items: Value) -> Value {
    json!({"type": "bulletList", "content": items})
}

fn item(blocks: Value) -> Value {
    json!({"type": "listItem", "content": blocks})
}

fn strong(s: &str) -> Value {
    marked(s, json!([{"type": "strong"}]))
}

/// Each case: markdown, the ADF content it must become, and the markdown
/// that ADF renders back as.
fn cases() -> Vec<(&'static str, Value, &'static str)> {
    vec![
        // Headings in a quote or item become bold paragraphs.
        (
            "> # Note",
            json!([quote(json!([para(json!([strong("Note")]))]))]),
            "> **Note**",
        ),
        (
            "> ## Heads up\n> deploy is frozen",
            json!([quote(json!([
                para(json!([strong("Heads up")])),
                para(json!([text("deploy is frozen")]))
            ]))]),
            "> **Heads up**\n>\n> deploy is frozen",
        ),
        (
            "- a\n\n  # h",
            json!([bullets(json!([item(json!([
                para(json!([text("a")])),
                para(json!([strong("h")]))
            ]))]))]),
            "- a\n\n  **h**",
        ),
        ("> #", json!([quote(json!([para(json!([]))]))]), ">"),
        // Rules are dropped; an emptied container keeps its empty paragraph.
        ("> ---", json!([quote(json!([para(json!([]))]))]), ">"),
        (
            "> a\n>\n> ***\n>\n> b",
            json!([quote(json!([
                para(json!([text("a")])),
                para(json!([text("b")]))
            ]))]),
            "> a\n>\n> b",
        ),
        (
            "- a\n\n  ***",
            json!([bullets(json!([item(json!([para(json!([text("a")]))]))]))]),
            "- a",
        ),
        // Nested quotes are unwrapped into their parent.
        (
            "> > nested",
            json!([quote(json!([para(json!([text("nested")]))]))]),
            "> nested",
        ),
        (
            "> outer\n>\n> > inner",
            json!([quote(json!([
                para(json!([text("outer")])),
                para(json!([text("inner")]))
            ]))]),
            "> outer\n>\n> inner",
        ),
        (
            "- > quote in list",
            json!([bullets(json!([item(json!([para(json!([text(
                "quote in list"
            )]))]))]))]),
            "- quote in list",
        ),
        (
            "- > # h",
            json!([bullets(json!([item(json!([para(json!([strong("h")]))]))]))]),
            "- **h**",
        ),
        (
            "> - # h\n>   ---\n>   > q",
            json!([quote(json!([bullets(json!([item(json!([
                para(json!([strong("h")])),
                para(json!([text("q")])),
            ]))]))]))]),
            "> - **h**\n>\n>   q",
        ),
        // Tables become one paragraph per row, the header row bold.
        (
            "- | in | list |\n  |---|---|\n  | 1 | 2 |",
            json!([bullets(json!([item(json!([
                para(json!([strong("in"), text(" | "), strong("list")])),
                para(json!([text("1 | 2")])),
            ]))]))]),
            "- **in** \\| **list**\n\n  1 \\| 2",
        ),
        (
            "> | a | b |\n> |---|---|\n> |  |  |\n> | | x |",
            json!([quote(json!([
                para(json!([strong("a"), text(" | "), strong("b")])),
                para(json!([text("| x")])),
            ]))]),
            "> **a** \\| **b**\n>\n> \\| x",
        ),
    ]
}

#[test]
fn test_disallowed_nesting_is_rewritten() {
    for (markdown, expected, rendered) in cases() {
        let content = to_content(markdown);
        assert_eq!(content, expected, "{markdown:?}");
        assert_eq!(from_content(content), rendered, "{markdown:?}");
        assert_round_trip(markdown);
    }
}

#[test]
fn test_heading_marks_survive_and_code_and_cards_stay_unbolded() {
    let content = to_content("> # a `x` *b* [l](https://e.com) ENG-1 ~~s~~");
    let link = json!({"type": "link", "attrs": {"href": "https://e.com"}});
    assert_eq!(
        content,
        json!([quote(json!([para(json!([
            strong("a"),
            text(" "),
            marked("x", json!([{"type": "code"}])),
            text(" "),
            marked("b", json!([{"type": "strong"}, {"type": "em"}])),
            text(" "),
            marked("l", json!([{"type": "strong"}, link])),
            text(" "),
            card("ENG-1"),
            text(" "),
            marked("s", json!([{"type": "strong"}, {"type": "strike"}])),
        ]))]))])
    );
    assert_round_trip("> # a `x` *b* [l](https://e.com) ENG-1 ~~s~~");
}

#[test]
fn test_top_level_and_table_cells_are_untouched() {
    let content = to_content("# h\n\n---\n\n| a |\n|---|\n| b |");
    let kinds: Vec<&str> = content
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["heading", "rule", "table"]);
}

#[test]
fn test_jira_quotes_holding_headings_still_render() {
    // The reverse direction renders whatever Jira sends, valid or not.
    let content = json!([quote(json!([
        {"type": "heading", "attrs": {"level": 2}, "content": [text("h")]},
        {"type": "rule"},
        quote(json!([para(json!([text("inner")]))])),
    ]))]);
    assert_eq!(from_content(content), "> ## h\n>\n> ---\n>\n> > inner");
}
