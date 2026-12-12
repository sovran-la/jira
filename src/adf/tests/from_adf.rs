//! ADF → markdown for the v1 constructs, one table entry per node and mark.

use serde_json::{Value, json};

use super::{from_content, marked, para, text};

fn strong(s: &str) -> Value {
    marked(s, json!([{"type": "strong"}]))
}

fn em(s: &str) -> Value {
    marked(s, json!([{"type": "em"}]))
}

fn link(s: &str, href: &str) -> Value {
    marked(s, json!([{"type": "link", "attrs": {"href": href}}]))
}

fn item(blocks: Value) -> Value {
    json!({"type": "listItem", "content": blocks})
}

fn item_text(s: &str) -> Value {
    item(json!([para(json!([text(s)]))]))
}

fn render_inline(inline: Value) -> String {
    from_content(json!([para(inline)]))
}

#[test]
fn test_blocks() {
    let br = json!({"type": "hardBreak"});
    let cases: Vec<(Value, &str)> = vec![
        (json!([]), ""),
        (
            json!([para(json!([text("a")])), para(json!([text("b")]))]),
            "a\n\nb",
        ),
        (json!([para(json!([text("a"), br, text("b")]))]), "a\\\nb"),
        (
            json!([{"type": "heading", "attrs": {"level": 3}, "content": [text("H")]}]),
            "### H",
        ),
        (
            json!([{"type": "heading", "attrs": {"level": 9}, "content": [text("H")]}]),
            "###### H",
        ),
        (
            json!([{"type": "heading", "content": [text("a"), br, text("b")]}]),
            "# a b",
        ),
        (
            json!([{"type": "heading", "attrs": {"level": 2}, "content": [text("C#")]}]),
            "## C\\#",
        ),
        (json!([{"type": "heading", "attrs": {"level": 2}}]), "##"),
        (json!([{"type": "rule"}]), "---"),
        (
            json!([{"type": "codeBlock", "attrs": {"language": "rust"}, "content": [text("fn x() {}\n// ok")]}]),
            "```rust\nfn x() {}\n// ok\n```",
        ),
        (
            json!([{"type": "codeBlock", "content": [text("has ``` inside")]}]),
            "````\nhas ``` inside\n````",
        ),
        (
            json!([{"type": "codeBlock", "attrs": {"language": "a b`c"}}]),
            "```abc\n```",
        ),
        (
            json!([{"type": "blockquote", "content": [para(json!([text("q")])), para(json!([text("r")]))]}]),
            "> q\n>\n> r",
        ),
        (json!([{"type": "blockquote", "content": []}]), ">"),
        (
            json!([{"type": "bulletList", "content": [item_text("a"), item_text("b")]}]),
            "- a\n- b",
        ),
        (
            json!([{"type": "orderedList", "attrs": {"order": 9}, "content": [item_text("a"), item_text("b")]}]),
            "9. a\n10. b",
        ),
        (
            json!([{"type": "orderedList", "content": [item_text("a")]}]),
            "1. a",
        ),
        (
            json!([{"type": "bulletList", "content": [item(json!([
                para(json!([text("a")])),
                {"type": "orderedList", "attrs": {"order": 1}, "content": [item_text("b")]},
            ]))]}]),
            "- a\n  1. b",
        ),
        (
            // An ordered list not starting at 1 cannot interrupt a paragraph.
            json!([{"type": "bulletList", "content": [item(json!([
                para(json!([text("a")])),
                {"type": "orderedList", "attrs": {"order": 4}, "content": [item_text("b")]},
            ]))]}]),
            "- a\n\n  4. b",
        ),
        (
            json!([{"type": "orderedList", "attrs": {"order": 10}, "content": [item(json!([
                para(json!([text("a")])),
                {"type": "codeBlock", "content": [text("x\n\ny")]},
            ]))]}]),
            "10. a\n\n    ```\n    x\n\n    y\n    ```",
        ),
        (
            json!([{"type": "bulletList", "content": [item(json!([
                {"type": "blockquote", "content": [para(json!([text("q")]))]},
            ]))]}]),
            "- > q",
        ),
        (
            json!([
                {"type": "bulletList", "content": [item_text("a")]},
                {"type": "bulletList", "content": [item_text("b")]},
                {"type": "bulletList", "content": [item_text("c")]},
            ]),
            "- a\n\n* b\n\n- c",
        ),
        (
            json!([
                {"type": "orderedList", "attrs": {"order": 1}, "content": [item_text("a")]},
                {"type": "orderedList", "attrs": {"order": 1}, "content": [item_text("b")]},
            ]),
            "1. a\n\n1) b",
        ),
        (
            json!([{"type": "bulletList", "content": [item(json!([]))]}]),
            "-",
        ),
    ];
    for (content, expected) in cases {
        assert_eq!(from_content(content.clone()), expected, "{content}");
    }
}

#[test]
fn test_marks_and_links() {
    let cases: Vec<(Value, &str)> = vec![
        (json!([strong("b")]), "**b**"),
        (json!([em("i")]), "*i*"),
        (json!([marked("s", json!([{"type": "strike"}]))]), "~~s~~"),
        (json!([marked("c", json!([{"type": "code"}]))]), "`c`"),
        (json!([marked("a`b", json!([{"type": "code"}]))]), "``a`b``"),
        (json!([marked("`a", json!([{"type": "code"}]))]), "`` `a ``"),
        (json!([marked(" a ", json!([{"type": "code"}]))]), "`  a  `"),
        (
            json!([marked("bi", json!([{"type": "strong"}, {"type": "em"}]))]),
            "**_bi_**",
        ),
        (
            json!([marked("bi", json!([{"type": "em"}, {"type": "strong"}]))]),
            "**_bi_**",
        ),
        // Whitespace inside a marked node moves outside the delimiters.
        (json!([text("a"), strong(" b "), text("c")]), "a **b** c"),
        (json!([strong("a"), text(" "), strong("b")]), "**a** **b**"),
        (json!([strong("a "), strong("b")]), "**a b**"),
        (json!([strong("a"), em("b")]), "**a**_b_"),
        // A code span inside bold stays inside it.
        (
            json!([
                strong("use "),
                marked("x", json!([{"type": "code"}])),
                strong(" here")
            ]),
            "**use `x` here**",
        ),
        // ADF forbids code with other marks; extra marks are ignored.
        (
            json!([marked("c", json!([{"type": "code"}, {"type": "strong"}]))]),
            "`c`",
        ),
        (json!([link("t", "https://e.com")]), "[t](https://e.com)"),
        (
            json!([link("https://e.com/x", "https://e.com/x")]),
            "<https://e.com/x>",
        ),
        (
            json!([link("t", "https://e.com/a b")]),
            "[t](<https://e.com/a b>)",
        ),
        (
            json!([link("t", "https://e.com/(x)")]),
            "[t](<https://e.com/(x)>)",
        ),
        (
            json!([link("t", "https://e.com/a\\b")]),
            "[t](https://e.com/a\\\\b)",
        ),
        (
            json!([link("[x]", "https://e.com")]),
            "[\\[x\\]](https://e.com)",
        ),
        (
            json!([marked(
                "b",
                json!([{"type": "strong"}, {"type": "link", "attrs": {"href": "https://e.com"}}])
            )]),
            "[**b**](https://e.com)",
        ),
        (
            json!([
                strong("a "),
                marked(
                    "b",
                    json!([{"type": "strong"}, {"type": "link", "attrs": {"href": "u"}}])
                ),
                strong(" c")
            ]),
            "**a** [**b**](u) **c**",
        ),
        (json!([link("t", "")]), "[t]()"),
        // Underline, colour and sub/sup have no markdown form.
        (
            json!([marked(
                "u",
                json!([{"type": "underline"}, {"type": "textColor", "attrs": {"color": "#f00"}}, {"type": "subsup", "attrs": {"type": "sub"}}, {"type": "backgroundColor"}])
            )]),
            "u",
        ),
    ];
    for (inline, expected) in cases {
        assert_eq!(render_inline(inline.clone()), expected, "{inline}");
    }
}

#[test]
fn test_escaping() {
    let cases: Vec<(&str, &str)> = vec![
        ("plain text", "plain text"),
        (
            "*a* _b_ `c` [d] <e> |f| ~g~ \\h",
            "\\*a\\* \\_b\\_ \\`c\\` \\[d\\] \\<e> \\|f\\| \\~g\\~ \\\\h",
        ),
        ("snake_case_name", "snake_case_name"),
        ("_lead and trail_", "\\_lead and trail\\_"),
        ("# not heading", "\\# not heading"),
        ("- not list", "\\- not list"),
        ("+ not list", "\\+ not list"),
        ("> not quote", "\\> not quote"),
        ("= not setext", "\\= not setext"),
        ("12. not ordered", "12\\. not ordered"),
        ("3) not ordered", "3\\) not ordered"),
        ("2024 was a year", "2024 was a year"),
        ("a - b # c > d", "a - b # c > d"),
        ("AT&T &amp; & x", "AT\\&T \\&amp; & x"),
        ("    leading spaces", "leading spaces"),
        ("emoji 🙂 and 漢字", "emoji 🙂 and 漢字"),
    ];
    for (input, expected) in cases {
        assert_eq!(render_inline(json!([text(input)])), expected, "{input:?}");
    }
    // Line-start rules apply after a hard break, too.
    assert_eq!(
        render_inline(json!([text("a"), {"type": "hardBreak"}, text("- b")])),
        "a\\\n\\- b"
    );
    // Newlines in text are hard breaks.
    assert_eq!(render_inline(json!([text("a\nb")])), "a\\\nb");
    // Breaks at the edges of a paragraph are dropped.
    assert_eq!(
        render_inline(json!([{"type": "hardBreak"}, text("a "), {"type": "hardBreak"}])),
        "a"
    );
}

#[test]
fn test_tables() {
    let cell = |kind: &str, inline: Value| json!({"type": kind, "content": [para(inline)]});
    let table = json!([{"type": "table", "content": [
        {"type": "tableRow", "content": [cell("tableHeader", json!([text("H1")])), cell("tableHeader", json!([strong("H2")]))]},
        {"type": "tableRow", "content": [
            cell("tableCell", json!([text("a|b"), {"type": "hardBreak"}, marked("x|y", json!([{"type": "code"}]))])),
        ]},
        {"type": "tableRow", "content": [
            {"type": "tableCell", "content": [
                para(json!([text("p1")])),
                para(json!([text("p2")])),
                {"type": "bulletList", "content": [item_text("i1"), item_text("i2")]},
                {"type": "codeBlock", "content": [text("c")]},
            ]},
            {"type": "tableCell", "content": []},
        ]},
    ]}]);
    assert_eq!(
        from_content(table),
        "| H1 | **H2** |\n| --- | --- |\n| a\\|b<br>`x\\|y` | |\n| p1<br>p2<br>- i1<br>- i2<br>`c` | |"
    );
    assert_eq!(from_content(json!([{"type": "table", "content": []}])), "");
    // A table with no header cells still gets a header row: the first.
    let headless = json!([{"type": "table", "content": [
        {"type": "tableRow", "content": [cell("tableCell", json!([text("a")]))]},
    ]}]);
    assert_eq!(from_content(headless), "| a |\n| --- |");
}
