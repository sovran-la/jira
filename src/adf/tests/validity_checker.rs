//! The strict checker itself: it accepts what the schema accepts and rejects
//! each schema violation for the expected reason.

use serde_json::{Value, json};

use super::validity::check_doc;

fn doc(content: Value) -> Value {
    json!({"type": "doc", "version": 1, "content": content})
}

fn para(text: &str) -> Value {
    json!({"type": "paragraph", "content": [{"type": "text", "text": text}]})
}

fn heading() -> Value {
    json!({"type": "heading", "attrs": {"level": 2}, "content": [{"type": "text", "text": "h"}]})
}

fn table() -> Value {
    json!({"type": "table", "content": [{"type": "tableRow", "content": [
        {"type": "tableHeader", "content": [para("a")]},
    ]}]})
}

fn quote(content: Value) -> Value {
    json!({"type": "blockquote", "content": content})
}

fn list(item_content: Value) -> Value {
    json!({"type": "bulletList", "content": [{"type": "listItem", "content": item_content}]})
}

fn rejects(content: Value, reason: &str) {
    let doc = doc(content);
    match check_doc(&doc) {
        Ok(()) => panic!("accepted invalid ADF ({reason}): {doc}"),
        Err(problem) => assert!(
            problem.contains(reason),
            "rejected for {problem:?}, expected {reason:?}"
        ),
    }
}

#[test]
fn test_accepts_every_shape_the_converter_writes() {
    let rule = json!({"type": "rule"});
    let code = json!({"type": "codeBlock", "attrs": {"language": "rust"}, "content": [{"type": "text", "text": "x"}]});
    let inline = json!({"type": "paragraph", "content": [
        {"type": "text", "text": "b", "marks": [{"type": "strong"}, {"type": "em"}, {"type": "strike"},
            {"type": "link", "attrs": {"href": "https://e.com"}}]},
        {"type": "hardBreak"},
        {"type": "text", "text": "c", "marks": [{"type": "code"}, {"type": "link", "attrs": {"href": "https://e.com"}}]},
        {"type": "inlineCard", "attrs": {"url": "https://acme.atlassian.net/browse/ENG-1"}},
    ]});
    let cell_blocks = json!({"type": "table", "content": [{"type": "tableRow", "content": [
        {"type": "tableCell", "content": [para("a"), heading(), rule, quote(json!([para("q")])), list(json!([para("l")]))]},
    ]}]});
    let all = doc(json!([
        para("p"),
        {"type": "paragraph"},
        heading(),
        inline,
        rule,
        code,
        {"type": "codeBlock", "content": []},
        quote(json!([para("q"), list(json!([para("i")])), code])),
        list(json!([para("i"), list(json!([para("n")])), code])),
        list(json!([list(json!([para("first child may be a list")]))])),
        {"type": "orderedList", "attrs": {"order": 3}, "content": [{"type": "listItem", "content": [para("o")]}]},
        table(),
        cell_blocks,
    ]));
    assert_eq!(check_doc(&all), Ok(()));
    assert_eq!(check_doc(&doc(json!([]))), Ok(()));
}

#[test]
fn test_rejects_blocks_a_quote_cannot_hold() {
    rejects(
        json!([quote(json!([heading()]))]),
        "\"heading\" not allowed in \"blockquote\"",
    );
    rejects(
        json!([quote(json!([{"type": "rule"}]))]),
        "\"rule\" not allowed in \"blockquote\"",
    );
    rejects(
        json!([quote(json!([table()]))]),
        "\"table\" not allowed in \"blockquote\"",
    );
    rejects(
        json!([quote(json!([quote(json!([para("x")]))]))]),
        "\"blockquote\" not allowed in \"blockquote\"",
    );
    rejects(json!([quote(json!([]))]), "too few children");
}

#[test]
fn test_rejects_blocks_a_list_item_cannot_hold() {
    rejects(
        json!([list(json!([heading()]))]),
        "\"heading\" not allowed in \"listItem\"",
    );
    rejects(
        json!([list(json!([{"type": "rule"}]))]),
        "\"rule\" not allowed in \"listItem\"",
    );
    rejects(
        json!([list(json!([table()]))]),
        "\"table\" not allowed in \"listItem\"",
    );
    rejects(
        json!([list(json!([quote(json!([para("x")]))]))]),
        "\"blockquote\" not allowed in \"listItem\"",
    );
    rejects(json!([list(json!([]))]), "too few children");
    rejects(json!([{"type": "bulletList", "content": []}]), "empty list");
    rejects(
        json!([{"type": "bulletList", "content": [para("x")]}]),
        "non-item in list",
    );
}

#[test]
fn test_rejects_bad_tables() {
    rejects(
        json!([{"type": "table", "content": []}]),
        "table without rows",
    );
    rejects(
        json!([{"type": "table", "content": [para("x")]}]),
        "non-row in table",
    );
    rejects(
        json!([{"type": "table", "content": [{"type": "tableRow", "content": [para("x")]}]}]),
        "non-cell in row",
    );
    let nested = json!([{"type": "table", "content": [{"type": "tableRow", "content": [
        {"type": "tableCell", "content": [table()]},
    ]}]}]);
    rejects(nested, "\"table\" not allowed in \"tableCell\"");
    let empty_cell = json!([{"type": "table", "content": [{"type": "tableRow", "content": [
        {"type": "tableCell", "content": []},
    ]}]}]);
    rejects(empty_cell, "too few children");
}

#[test]
fn test_rejects_bad_inline_content() {
    let p = |inline: Value| json!([{"type": "paragraph", "content": [inline]}]);
    rejects(p(para("x")), "\"paragraph\" is not inline");
    rejects(
        p(json!({"type": "text", "text": ""})),
        "empty or missing text",
    );
    rejects(
        p(json!({"type": "text", "text": "x", "marks": []})),
        "empty marks",
    );
    rejects(
        p(json!({"type": "text", "text": "x", "marks": [{"type": "underline"}]})),
        "unknown mark",
    );
    rejects(
        p(json!({"type": "text", "text": "x", "marks": [{"type": "em"}, {"type": "em"}]})),
        "duplicate mark",
    );
    rejects(
        p(json!({"type": "text", "text": "x", "marks": [{"type": "code"}, {"type": "strong"}]})),
        "code combined with a mark other than link",
    );
    rejects(
        p(json!({"type": "text", "text": "x", "marks": [{"type": "link", "attrs": {}}]})),
        "missing attr",
    );
    rejects(
        p(json!({"type": "inlineCard", "attrs": {}})),
        "missing attr",
    );
    rejects(
        json!([{"type": "codeBlock", "content": [{"type": "text", "text": "x", "marks": [{"type": "code"}]}]}]),
        "unexpected key \"marks\"",
    );
    rejects(
        json!([{"type": "heading", "content": [{"type": "text", "text": "h"}]}]),
        "missing attr",
    );
    rejects(
        json!([{"type": "heading", "attrs": {"level": 7}, "content": []}]),
        "bad level",
    );
}

#[test]
fn test_rejects_unknown_types_and_keys() {
    rejects(
        json!([{"type": "panel", "content": [para("x")]}]),
        "\"panel\" not allowed in \"doc\"",
    );
    rejects(
        json!([{"type": "paragraph", "marks": [], "content": []}]),
        "unexpected key \"marks\"",
    );
    rejects(
        json!([{"type": "rule", "content": []}]),
        "unexpected key \"content\"",
    );
    assert!(check_doc(&json!({"type": "doc", "version": 2, "content": []})).is_err());
    assert!(check_doc(&json!({"type": "paragraph", "content": []})).is_err());
    assert!(check_doc(&json!({"type": "doc", "version": 1})).is_err());
}
