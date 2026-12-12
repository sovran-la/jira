//! Markdown → ADF: an inline link whose text is exactly its own destination,
//! a browse URL on the site, becomes a card; every other link keeps its
//! link mark.

use serde_json::{Value, json};

use super::{
    assert_round_trip, assert_valid, from_content, marked, para, projects, text, to_content,
};
use crate::adf::markdown_to_adf;

const U: &str = "https://acme.atlassian.net/browse/ENG-7";

fn card(url: &str) -> Value {
    json!({"type": "inlineCard", "attrs": {"url": url}})
}

fn link(s: &str, href: &str) -> Value {
    marked(s, json!([{"type": "link", "attrs": {"href": href}}]))
}

/// The inline content of a one-paragraph document.
fn inline(markdown: &str) -> Value {
    let content = to_content(markdown);
    assert_eq!(content[0]["type"], "paragraph", "{markdown:?}: {content}");
    content[0]["content"].clone()
}

#[test]
fn test_link_to_itself_becomes_a_card() {
    let cases: Vec<(String, Value)> = vec![
        (format!("[{U}]({U})"), json!([card(U)])),
        (format!("[{U}]({U})x"), json!([card(U), text("x")])),
        (format!("x[{U}]({U})"), json!([text("x"), card(U)])),
        (format!("[{U}](<{U}>)"), json!([card(U)])),
        // Rewritten onto the configured site, as bare URLs are.
        (
            "[http://ACME.atlassian.net/browse/ENG-7](http://ACME.atlassian.net/browse/ENG-7)"
                .to_string(),
            json!([card(U)]),
        ),
        (
            "[https://acme.atlassian.net/browse/ENG-7?a=1#c](https://acme.atlassian.net/browse/ENG-7?a=1#c)"
                .to_string(),
            json!([card("https://acme.atlassian.net/browse/ENG-7?a=1#c")]),
        ),
        // A card cannot carry marks; the surrounding bold stays on the text.
        (
            format!("**a[{U}]({U})b**"),
            json!([
                marked("a", json!([{"type": "strong"}])),
                card(U),
                marked("b", json!([{"type": "strong"}]))
            ]),
        ),
        // Two in a row are two cards.
        (
            format!("[{U}]({U})[{U}]({U})"),
            json!([card(U), card(U)]),
        ),
        // A card made from a link does not stop a key next to it.
        (format!("[{U}]({U})ENG-8"), json!([card(U), card(&U.replace("7", "8"))])),
    ];
    for (markdown, expected) in cases {
        assert_eq!(inline(&markdown), expected, "{markdown:?}");
        assert_round_trip(&markdown);
    }
}

#[test]
fn test_other_links_keep_their_link_mark() {
    let bold_link = marked(
        U,
        json!([{"type": "strong"}, {"type": "link", "attrs": {"href": U}}]),
    );
    let cases: Vec<(String, Value)> =
        vec![
        // The author chose the text.
        (format!("[ENG-7]({U})"), json!([link("ENG-7", U)])),
        (format!("[{U} x]({U})"), json!([link(&format!("{U} x"), U)])),
        (
            format!("[{U}](https://acme.atlassian.net/browse/ENG-8)"),
            json!([link(U, "https://acme.atlassian.net/browse/ENG-8")]),
        ),
        // Host case differs between text and destination.
        (
            format!("[https://ACME.atlassian.net/browse/ENG-7]({U})"),
            json!([link("https://ACME.atlassian.net/browse/ENG-7", U)]),
        ),
        // Autolinks, formatted text and other link types stay links.
        (format!("<{U}>"), json!([link(U, U)])),
        (format!("[**{U}**]({U})"), json!([bold_link])),
        (
            format!("[`{U}`]({U})"),
            json!([marked(U, json!([{"type": "code"}, {"type": "link", "attrs": {"href": U}}]))]),
        ),
        (format!("[{U}][r]\n\n[r]: {U}"), json!([link(U, U)])),
        (format!("[{U}]\n\n[{U}]: {U}"), json!([link(U, U)])),
        // An image is a link to its URL, never a card.
        (format!("![{U}]({U})"), json!([link(U, U)])),
        // Another host, or not a browse URL.
        (
            "[https://other.atlassian.net/browse/ENG-7](https://other.atlassian.net/browse/ENG-7)"
                .to_string(),
            json!([link(
                "https://other.atlassian.net/browse/ENG-7",
                "https://other.atlassian.net/browse/ENG-7"
            )]),
        ),
        (
            "[https://acme.atlassian.net/wiki/x](https://acme.atlassian.net/wiki/x)".to_string(),
            json!([link(
                "https://acme.atlassian.net/wiki/x",
                "https://acme.atlassian.net/wiki/x"
            )]),
        ),
    ];
    for (markdown, expected) in cases {
        assert_eq!(inline(&markdown), expected, "{markdown:?}");
    }
}

#[test]
fn test_no_site_means_no_card() {
    let doc = markdown_to_adf(&format!("[{U}]({U})"), "", &projects());
    assert_valid(&doc);
    assert_eq!(doc["content"], json!([para(json!([link(U, U)]))]));
}

#[test]
fn test_link_cards_in_headings_and_cells() {
    assert_eq!(
        to_content(&format!("# [{U}]({U})x")),
        json!([{"type": "heading", "attrs": {"level": 1}, "content": [card(U), text("x")]}])
    );
    let table = to_content(&format!("| h |\n|---|\n| [{U}]({U})x |"));
    assert_eq!(
        table[0]["content"][1]["content"][0]["content"][0]["content"],
        json!([card(U), text("x")])
    );
    assert_round_trip(&format!("# [{U}]({U})x"));
    assert_round_trip(&format!("| h |\n|---|\n| [{U}]({U})x |"));
    assert_round_trip(&format!("- [{U}]({U})x\n- > [{U}]({U})"));
}

#[test]
fn test_link_card_site_check_uses_the_configured_site() {
    let doc = markdown_to_adf(
        &format!("[{U}]({U})"),
        "https://other.atlassian.net",
        &projects(),
    );
    assert_valid(&doc);
    assert_eq!(doc["content"], json!([para(json!([link(U, U)]))]));
}

#[test]
fn test_escapes_splitting_the_text_still_match() {
    let markdown = format!("[https://acme.atlassian.net/browse/ENG\\-7]({U})");
    assert_eq!(inline(&markdown), json!([card(U)]));
}

#[test]
fn test_self_link_in_image_alt_text_keeps_the_text_before_the_image() {
    let img = "http://img/x.png";
    let strong = marked("bar", json!([{"type": "strong"}]));
    let cases: Vec<(String, Value)> = vec![
        (
            format!("foo ![a [{U}]({U})]({img})"),
            json!([text("foo "), link(&format!("a {U}"), img)]),
        ),
        (
            format!("foo **bar** ![[{U}]({U})]({img}) baz"),
            json!([text("foo "), strong, text(" "), link(U, img), text(" baz")]),
        ),
        // Escapes and entities split the link text into several events.
        (
            format!("a b c ![[https://acme.atlassian.net/browse/ENG\\-7]({U})]({img})"),
            json!([text("a b c "), link(U, img)]),
        ),
        (
            format!("a *b* c ![[https://acme.atlassian.net/browse/ENG&#45;7]({U})]({img})"),
            json!([
                text("a "),
                marked("b", json!([{"type": "em"}])),
                text(" c "),
                link(U, img)
            ]),
        ),
    ];
    for (markdown, expected) in cases {
        assert_eq!(inline(&markdown), expected, "{markdown:?}");
    }
}

#[test]
fn test_link_card_as_first_content_of_a_tight_list_item() {
    // The item's implicit paragraph opens inside the link.
    let items = to_content(&format!("- [{U}]({U})\n- x[{U}]({U})y"));
    let item = |content: Value| json!({"type": "listItem", "content": [para(content)]});
    assert_eq!(
        items,
        json!([{"type": "bulletList", "content": [
            item(json!([card(U)])),
            item(json!([text("x"), card(U), text("y")])),
        ]}])
    );
}

#[test]
fn test_link_marks_to_browse_urls_never_come_back_as_cards() {
    let spaced = "https://acme.atlassian.net/browse/ENG-7?q=a b";
    for (href, markdown) in [
        (U, format!("<{U}>")),
        (spaced, format!("[{spaced}](<{spaced}>)")),
    ] {
        let content = json!([para(json!([link(href, href)]))]);
        let rendered = from_content(content.clone());
        assert_eq!(rendered, markdown);
        assert_eq!(to_content(&rendered), content, "{rendered:?}");
    }
    // The text equals the href only once its nodes are joined: one part
    // split off, or carrying a mark markdown drops.
    let head = "https://acme.atlassian.net/browse/";
    let underlined = json!([{"type": "underline"}, {"type": "link", "attrs": {"href": U}}]);
    for split in [
        json!([link(head, U), link("ENG-7", U)]),
        json!([link(head, U), marked("ENG-7", underlined)]),
        json!([link(head, U), link("ENG", U), link("-7", U)]),
    ] {
        let rendered = from_content(json!([para(split.clone())]));
        assert_eq!(rendered, format!("<{U}>"), "{split}");
        assert_eq!(to_content(&rendered), json!([para(json!([link(U, U)]))]));
    }
    // Formatting the author chose keeps the explicit form, still a link.
    let bold = json!([{"type": "strong"}, {"type": "link", "attrs": {"href": U}}]);
    let content = json!([para(json!([link(head, U), marked("ENG-7", bold)]))]);
    let rendered = from_content(content.clone());
    assert_eq!(rendered, format!("[{head}**ENG-7**]({U})"));
    assert_eq!(to_content(&rendered), content, "{rendered:?}");
}

#[test]
fn test_card_urls_with_markdown_characters_round_trip() {
    for url in [
        "https://acme.atlassian.net/browse/ENG-7?a=1&amp;b=2",
        "https://acme.atlassian.net/browse/ENG-7?a=*b*|c_d_",
        "https://acme.atlassian.net/browse/ENG-7?a=(b)",
    ] {
        let content = json!([para(json!([card(url), text("x")]))]);
        let rendered = from_content(content.clone());
        assert!(rendered.starts_with('['), "{rendered:?}");
        assert_eq!(to_content(&rendered), content, "{rendered:?}");
        assert_round_trip(&rendered);
        let table = format!("| h |\n| --- |\n| {rendered} |");
        let cell = &to_content(&table)[0]["content"][1]["content"][0]["content"][0];
        assert_eq!(cell["content"], json!([card(url), text("x")]), "{table:?}");
        assert_round_trip(&table);
    }
}

#[test]
fn test_card_urls_that_cannot_be_autolinks_come_back_as_links() {
    // A browse URL with a space or backslash is never a card from markdown:
    // a link mark to it, with the URL as text, renders this same way and
    // must stay a link. The explicit form keeps the URL as a link.
    for (url, written) in [
        (
            "https://acme.atlassian.net/browse/ENG-7?q=a b",
            "[https://acme.atlassian.net/browse/ENG-7?q=a b](<https://acme.atlassian.net/browse/ENG-7?q=a b>)x",
        ),
        (
            "https://acme.atlassian.net/browse/ENG-7#a\\b",
            "[https://acme.atlassian.net/browse/ENG-7#a\\\\b](https://acme.atlassian.net/browse/ENG-7#a\\\\b)x",
        ),
    ] {
        let rendered = from_content(json!([para(json!([card(url), text("x")]))]));
        assert_eq!(rendered, written);
        assert_eq!(
            to_content(&rendered),
            json!([para(json!([link(url, url), text("x")]))])
        );
    }
}
