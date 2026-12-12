//! Markdown → ADF, inline level: marks, links, breaks and the tidy pass.

use serde_json::{Value, json};

use super::{card, marked, para, text, to_content};

fn inline(markdown: &str) -> Value {
    let content = to_content(markdown);
    assert_eq!(
        content.as_array().unwrap().len(),
        1,
        "{markdown:?}: {content}"
    );
    assert_eq!(content[0]["type"], "paragraph", "{markdown:?}");
    content[0]["content"].clone()
}

fn link(href: &str) -> Value {
    json!({"type": "link", "attrs": {"href": href}})
}

const STRONG: &str = r#"{"type":"strong"}"#;
const EM: &str = r#"{"type":"em"}"#;
const STRIKE: &str = r#"{"type":"strike"}"#;
const CODE: &str = r#"{"type":"code"}"#;

fn marks(names: &[&str]) -> Value {
    Value::Array(
        names
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect(),
    )
}

#[test]
fn test_marks() {
    let cases: Vec<(&str, Value)> = vec![
        ("**b**", json!([marked("b", marks(&[STRONG]))])),
        ("__b__", json!([marked("b", marks(&[STRONG]))])),
        ("*i*", json!([marked("i", marks(&[EM]))])),
        ("_i_", json!([marked("i", marks(&[EM]))])),
        ("~~s~~", json!([marked("s", marks(&[STRIKE]))])),
        ("~s~", json!([marked("s", marks(&[STRIKE]))])),
        ("`c`", json!([marked("c", marks(&[CODE]))])),
        ("***bi***", json!([marked("bi", marks(&[STRONG, EM]))])),
        (
            "~~**sb**~~",
            json!([marked("sb", marks(&[STRONG, STRIKE]))]),
        ),
        // Nested same mark collapses to one.
        ("**a **b** c**", json!([marked("a b c", marks(&[STRONG]))])),
        (
            "**a *b* c**",
            json!([
                marked("a", marks(&[STRONG])),
                text(" "),
                marked("b", marks(&[STRONG, EM])),
                text(" "),
                marked("c", marks(&[STRONG])),
            ]),
        ),
        (
            "x**y**z",
            json!([text("x"), marked("y", marks(&[STRONG])), text("z")]),
        ),
    ];
    for (markdown, expected) in cases {
        assert_eq!(inline(markdown), expected, "{markdown:?}");
    }
}

#[test]
fn test_code_drops_marks_other_than_link() {
    let cases: Vec<(&str, Value)> = vec![
        ("**`c`**", json!([marked("c", marks(&[CODE]))])),
        ("*~~`c`~~*", json!([marked("c", marks(&[CODE]))])),
        (
            "[`c`](https://example.com)",
            json!([marked(
                "c",
                json!([{"type": "code"}, link("https://example.com")])
            )]),
        ),
        (
            "**[`c`](https://example.com)**",
            json!([marked(
                "c",
                json!([{"type": "code"}, link("https://example.com")])
            )]),
        ),
        (
            "**a`c`b**",
            json!([
                marked("a", marks(&[STRONG])),
                marked("c", marks(&[CODE])),
                marked("b", marks(&[STRONG])),
            ]),
        ),
        // Code keeps its own spaces (beyond the one markdown strips each
        // side); nothing is trimmed or linked in it.
        ("`  ENG-1  `", json!([marked(" ENG-1 ", marks(&[CODE]))])),
    ];
    for (markdown, expected) in cases {
        assert_eq!(inline(markdown), expected, "{markdown:?}");
    }
}

#[test]
fn test_links() {
    let cases: Vec<(&str, Value)> = vec![
        (
            "[t](https://e.com)",
            json!([marked("t", json!([link("https://e.com")]))]),
        ),
        (
            "[**b** t](https://e.com)",
            json!([
                marked("b", json!([{"type": "strong"}, link("https://e.com")])),
                marked(" t", json!([link("https://e.com")])),
            ]),
        ),
        (
            "<https://e.com/x>",
            json!([marked("https://e.com/x", json!([link("https://e.com/x")]))]),
        ),
        (
            "<a@e.com>",
            json!([marked("a@e.com", json!([link("mailto:a@e.com")]))]),
        ),
        (
            "[r][ref]\n\n[ref]: https://e.com/r",
            json!([marked("r", json!([link("https://e.com/r")]))]),
        ),
        // Images have no ADF form here: alt text linked to the image.
        (
            "![alt](https://e.com/i.png)",
            json!([marked("alt", json!([link("https://e.com/i.png")]))]),
        ),
        (
            "![](https://e.com/i.png)",
            json!([marked(
                "https://e.com/i.png",
                json!([link("https://e.com/i.png")])
            )]),
        ),
        (
            "[![alt](https://e.com/i.png)](https://e.com/page)",
            json!([marked("alt", json!([link("https://e.com/page")]))]),
        ),
        // A link whose URL is a browse URL keeps its link mark.
        (
            "[the bug](https://acme.atlassian.net/browse/ENG-1)",
            json!([marked(
                "the bug",
                json!([link("https://acme.atlassian.net/browse/ENG-1")])
            )]),
        ),
        (
            "<https://acme.atlassian.net/browse/ENG-1>",
            json!([marked(
                "https://acme.atlassian.net/browse/ENG-1",
                json!([link("https://acme.atlassian.net/browse/ENG-1")])
            )]),
        ),
        // Keys in link text are not linked again.
        (
            "[ENG-1 fix](https://e.com)",
            json!([marked("ENG-1 fix", json!([link("https://e.com")]))]),
        ),
        ("[undefined][nope]", json!([text("[undefined][nope]")])),
    ];
    for (markdown, expected) in cases {
        assert_eq!(inline(markdown), expected, "{markdown:?}");
    }
}

#[test]
fn test_breaks_and_whitespace() {
    let br = json!({"type": "hardBreak"});
    let cases: Vec<(&str, Value)> = vec![
        ("a\nb", json!([text("a b")])),
        ("a  \nb", json!([text("a"), br, text("b")])),
        ("a\\\nb", json!([text("a"), br, text("b")])),
        ("a <br> b", json!([text("a"), br, text("b")])),
        ("a<BR />b", json!([text("a"), br, text("b")])),
        ("<br>a<br>", json!([text("a")])),
        ("a<br><br>b", json!([text("a"), br, br, text("b")])),
        ("a <span>b</span>", json!([text("a <span>b</span>")])),
        // Delimited marks never start or end on whitespace in ADF we write.
        ("** a **", json!([text("** a **")])),
        ("**a\nb**", json!([marked("a b", marks(&[STRONG]))])),
        (
            "**a  \nb**",
            json!([
                marked("a", marks(&[STRONG])),
                br,
                marked("b", marks(&[STRONG]))
            ]),
        ),
        ("a&nbsp;", json!([text("a\u{a0}")])),
        ("&amp;&lt;&#65;", json!([text("&<A")])),
        ("\\*\\_\\`", json!([text("*_`")])),
    ];
    for (markdown, expected) in cases {
        assert_eq!(inline(markdown), expected, "{markdown:?}");
    }
}

#[test]
fn test_smart_links_respect_marks_and_neighbours() {
    let cases: Vec<(&str, Value)> = vec![
        ("ENG-1", json!([card("ENG-1")])),
        ("**ENG-1**", json!([card("ENG-1")])),
        (
            "*see ENG-1 now*",
            json!([
                marked("see", marks(&[EM])),
                text(" "),
                card("ENG-1"),
                text(" "),
                marked("now", marks(&[EM])),
            ]),
        ),
        // The key's neighbours are judged across node boundaries.
        (
            "x**ENG-1**",
            json!([text("x"), marked("ENG-1", marks(&[STRONG]))]),
        ),
        (
            "**ENG-1**x",
            json!([marked("ENG-1", marks(&[STRONG])), text("x")]),
        ),
        (
            "`a`ENG-1",
            json!([marked("a", marks(&[CODE])), text("ENG-1")]),
        ),
        (
            "`a` ENG-1",
            json!([marked("a", marks(&[CODE])), text(" "), card("ENG-1")]),
        ),
        ("ENG\\-1", json!([card("ENG-1")])),
    ];
    for (markdown, expected) in cases {
        assert_eq!(inline(markdown), expected, "{markdown:?}");
    }
    assert_eq!(to_content("ENG-1")[0], para(json!([card("ENG-1")])));
}
