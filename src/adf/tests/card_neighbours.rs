//! Cards next to text that a bare key or bare URL would run into: each is
//! written in a form that re-parses as the same card, and the markdown is a
//! fixed point after.

use serde_json::{Value, json};

use super::fixed_point::assert_adf_stable;
use super::{SITE, assert_round_trip, assert_valid, from_content, marked, para, projects, text};
use crate::adf::markdown_to_adf;

pub(super) const U7: &str = "https://acme.atlassian.net/browse/ENG-7";
pub(super) const U8: &str = "https://acme.atlassian.net/browse/ENG-8";

pub(super) fn card(url: &str) -> Value {
    json!({"type": "inlineCard", "attrs": {"url": url}})
}

/// `[url](url)`, the explicit form of a card.
pub(super) fn explicit(url: &str) -> String {
    format!("[{url}]({url})")
}

/// One paragraph of `inline` renders as `markdown` and comes back as the
/// same paragraph.
pub(super) fn assert_stable(inline: Value, markdown: &str) {
    assert_adf_stable(json!([para(inline)]), markdown);
}

/// One paragraph of `inline` renders as `markdown`, which converts to
/// `back` (for cards markdown → ADF cannot recreate).
pub(super) fn assert_renders(inline: Value, markdown: &str, back: Value) {
    let rendered = from_content(json!([para(inline)]));
    assert_eq!(rendered, markdown);
    let doc = markdown_to_adf(&rendered, SITE, &projects());
    assert_valid(&doc);
    assert_eq!(doc["content"], json!([para(back)]), "{rendered:?}");
    assert_round_trip(&rendered);
}

#[test]
fn test_todo_triggers_keep_the_same_card() {
    // Jira's editor produces a card directly followed by a letter.
    assert_stable(json!([card(U7), text("x")]), &format!("{}x", explicit(U7)));
    // A digit after the card must never make it a card to ENG-71.
    let first = markdown_to_adf(
        "**https://acme.atlassian.net/browse/ENG-7**1.",
        SITE,
        &projects(),
    );
    assert_eq!(
        first["content"],
        json!([para(json!([card(U7), text("1.")]))])
    );
    assert_stable(
        json!([card(U7), text("1.")]),
        &format!("{}1.", explicit(U7)),
    );
    assert_round_trip("**https://acme.atlassian.net/browse/ENG-7**1.");
}

#[test]
fn test_word_characters_after_a_card() {
    for (after, written) in [
        ("x", "x"),
        ("1", "1"),
        ("_1", "\\_1"),
        ("é", "é"),
        ("x and more", "x and more"),
    ] {
        assert_stable(
            json!([card(U7), text(after)]),
            &format!("{}{written}", explicit(U7)),
        );
    }
}

#[test]
fn test_punctuation_and_edges_keep_the_bare_key() {
    for after in [".", ",", ")", "-", ". next", "-3", " x", ":"] {
        assert_stable(json!([card(U7), text(after)]), &format!("ENG-7{after}"));
    }
    assert_stable(json!([card(U7)]), "ENG-7");
    assert_stable(json!([text("see "), card(U7)]), "see ENG-7");
    assert_stable(json!([text("("), card(U7), text(")")]), "(ENG-7)");
    assert_stable(
        json!([card(U7), {"type": "hardBreak"}, text("x")]),
        "ENG-7\\\nx",
    );
}

#[test]
fn test_marked_text_after_a_card() {
    let strong = json!([{"type": "strong"}]);
    let em = json!([{"type": "em"}]);
    // Delimiters already separate the URL from the word, as before.
    assert_stable(
        json!([card(U7), marked("x", strong.clone())]),
        &format!("{U7}**x**"),
    );
    assert_stable(json!([card(U7), marked("x", em)]), &format!("{U7}*x*"));
    assert_stable(
        json!([card(U7), marked("1", strong.clone())]),
        &format!("{U7}**1**"),
    );
    // `**` between a key or URL character and punctuation would not open
    // bold, so the bold would be lost.
    assert_stable(
        json!([card(U7), marked(".x", strong.clone())]),
        &format!("{}**.x**", explicit(U7)),
    );
    let ops = "https://acme.atlassian.net/browse/OPS-3";
    assert_stable(
        json!([card(ops), marked("! é", strong.clone())]),
        &format!("{}**! é**", explicit(ops)),
    );
    // Inside bold, the card and the word share one text run.
    assert_stable(
        json!([marked("a", strong.clone()), card(U7), marked("b", strong)]),
        &format!("**a{}b**", explicit(U7)),
    );
    let code = json!([{"type": "code"}]);
    assert_stable(json!([card(U7), marked("x", code)]), &format!("{U7}`x`"));
}

#[test]
fn test_formatting_further_back_decides_the_form() {
    let strong = json!([{"type": "strong"}]);
    // After code, the open delimiters depend on text further back.
    let code = json!([{"type": "code"}]);
    assert_stable(
        json!([marked("c", code), card(U7), marked("x", strong.clone())]),
        &format!("`c`{}**x**", explicit(U7)),
    );
    // A link closes its delimiters, so the bold after the card opens anew.
    let link = json!([{"type": "link", "attrs": {"href": "https://e.com"}}]);
    assert_stable(
        json!([marked("l.", link), card(U7), marked("x", strong.clone())]),
        &format!("[l.](https://e.com){U7}**x**"),
    );
    // Even bold inside the link: its `**` closes before the `]`.
    let bold_link =
        json!([{"type": "strong"}, {"type": "link", "attrs": {"href": "https://e.com"}}]);
    assert_stable(
        json!([
            marked("l.", bold_link),
            card(U7),
            marked("x", strong.clone())
        ]),
        &format!("[**l.**](https://e.com){U7}**x**"),
    );
    // Bold punctuation before the card leaves the bold open: the word after
    // shares the run, so the card must not be a bare URL.
    assert_stable(
        json!([
            marked("(", strong.clone()),
            card(U7),
            marked("x", strong.clone())
        ]),
        &format!("**({}x**", explicit(U7)),
    );
    // Bold punctuation on both sides: the card may share the bold run, but
    // which is not worked out, so the explicit form is used.
    assert_stable(
        json!([marked("a.", strong.clone()), card(U7), marked(".b", strong)]),
        &format!("**a.{}.b**", explicit(U7)),
    );
}

#[test]
fn test_text_split_across_nodes_after_a_card() {
    let url = "https://acme.atlassian.net/browse/ENG-7?focusedCommentId=1";
    // Separate text nodes with the same marks merge into one run.
    assert_renders(
        json!([card(url), text("."), text("x")]),
        &format!("{}.x", explicit(url)),
        json!([card(url), text(".x")]),
    );
    assert_renders(
        json!([card(U7), text("."), text("x")]),
        "ENG-7.x",
        json!([card(U7), text(".x")]),
    );
}

#[test]
fn test_word_characters_before_a_card() {
    for (before, written) in [("x", "x"), ("1", "1"), ("a_b", "a_b"), ("é", "é")] {
        assert_stable(
            json!([text(before), card(U7)]),
            &format!("{written}{}", explicit(U7)),
        );
    }
    // Before a card, `_`, `-` and `/` stop the key but not the URL.
    assert_stable(json!([text("_"), card(U7)]), &format!("\\_{U7}"));
    assert_stable(json!([text("a-"), card(U7)]), &format!("a-{U7}"));
    assert_stable(json!([text("a/"), card(U7)]), &format!("a/{U7}"));
    // Bold does not separate what comes before the URL.
    assert_stable(
        json!([marked("x", json!([{"type": "strong"}])), card(U7)]),
        &format!("**x**{}", explicit(U7)),
    );
}

#[test]
fn test_word_characters_on_both_sides() {
    assert_stable(
        json!([text("a"), card(U7), text("b")]),
        &format!("a{}b", explicit(U7)),
    );
    assert_stable(
        json!([text("1"), card(U7), text("2")]),
        &format!("1{}2", explicit(U7)),
    );
}

#[test]
fn test_text_ending_in_a_url_before_a_card() {
    // A bare key or URL would continue the URL before it.
    assert_stable(
        json!([text("see http://e.com/"), card(U7)]),
        &format!("see http://e.com/{}", explicit(U7)),
    );
    assert_stable(
        json!([text("see https://e.com."), card(U7), text(" ok")]),
        &format!("see https://e.com.{} ok", explicit(U7)),
    );
}
