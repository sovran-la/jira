//! Regressions for content that used to change on its second round trip.

use serde_json::{Value, json};

use super::{SITE, assert_round_trip, assert_valid, from_content, marked, para, projects, text};
use crate::adf::markdown_to_adf;

/// ADF content renders as `markdown`, which converts back to the same ADF.
pub(super) fn assert_adf_stable(content: Value, markdown: &str) {
    let rendered = from_content(content.clone());
    assert_eq!(rendered, markdown, "rendered markdown for {content}");
    let doc = markdown_to_adf(&rendered, SITE, &projects());
    assert_valid(&doc);
    assert_eq!(doc["content"], content, "ADF changed for {rendered:?}");
    assert_round_trip(&rendered);
}

fn link(s: &str, href: &str) -> Value {
    marked(s, json!([{"type": "link", "attrs": {"href": href}}]))
}

fn card_url(url: &str) -> Value {
    json!({"type": "inlineCard", "attrs": {"url": url}})
}

const BROWSE: &str = "https://acme.atlassian.net/browse/ENG-7";

#[test]
fn test_bang_before_a_link_is_not_an_image() {
    assert_adf_stable(
        json!([para(json!([
            text("Done!"),
            link("PR", "https://x.example")
        ]))]),
        "Done\\![PR](https://x.example)",
    );
    assert_adf_stable(
        json!([para(json!([text("!"), link("b", "https://x.example")]))]),
        "\\![b](https://x.example)",
    );
    // An autolink after `!` was never an image, and stays as it was.
    assert_adf_stable(
        json!([para(json!([
            text("Go!"),
            link("https://x.example", "https://x.example")
        ]))]),
        "Go!<https://x.example>",
    );
    assert_round_trip("Done\\![PR](https://x.example)");
    assert_round_trip("Done! [PR](https://x.example)");
}

#[test]
fn test_non_breaking_space_text_is_kept() {
    assert_adf_stable(json!([para(json!([text("\u{a0}")]))]), "\u{a0}");
    assert_adf_stable(
        json!([para(
            json!([text("a"), {"type": "hardBreak"}, text("\u{a0}")])
        )]),
        "a\\\n\u{a0}",
    );
    assert_adf_stable(
        json!([para(json!([text("\u{a0}x\u{a0}")]))]),
        "\u{a0}x\u{a0}",
    );
    assert_round_trip("\u{a0}");
    assert_round_trip("\u{a0}\u{a0}");
}

#[test]
fn test_browse_url_card_next_to_word_characters_keeps_its_card() {
    let strong = json!([{"type": "strong"}]);
    // As a bare key, `ENG-7**x**` would not re-parse as a key.
    assert_adf_stable(
        json!([para(json!([card_url(BROWSE), marked("x", strong.clone())]))]),
        "https://acme.atlassian.net/browse/ENG-7**x**",
    );
    assert_adf_stable(
        json!([para(json!([text("a-"), card_url(BROWSE)]))]),
        "a-https://acme.atlassian.net/browse/ENG-7",
    );
    // Where the bare key does re-parse, it is still written as the key.
    assert_adf_stable(
        json!([para(json!([
            card_url(BROWSE),
            text(". "),
            marked("x", strong)
        ]))]),
        "ENG-7. **x**",
    );
    assert_round_trip("https://acme.atlassian.net/browse/ENG-7**x**");
    assert_round_trip("https://acme.atlassian.net/browse/ENG-7`x`");
    assert_round_trip(
        "a-https://acme.atlassian.net/browse/ENG-7 and /https://acme.atlassian.net/browse/ENG-8",
    );
}
