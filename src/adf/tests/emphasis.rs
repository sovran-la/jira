//! Emphasis that markdown can only reopen in some forms: the rendered
//! delimiters always re-parse as the marks they were written for, and marks
//! no markdown form can express there are dropped rather than written as
//! literal `*` or `_`.

use serde_json::{Value, json};

use super::card_neighbours::{U7, card, explicit};
use super::fixed_point::assert_adf_stable;
use super::{SITE, assert_round_trip, from_content, marked, para, projects, text, to_content};
use crate::adf::inline_md::{Mode, render_within};
use crate::adf::markdown_to_adf;

fn strong() -> Value {
    json!([{"type": "strong"}])
}

fn em() -> Value {
    json!([{"type": "em"}])
}

/// ADF content renders as `markdown`, which converts back to `back`, and is
/// a fixed point from there.
fn assert_lossy(content: Value, markdown: &str, back: Value) {
    let rendered = from_content(content);
    assert_eq!(rendered, markdown);
    assert_eq!(to_content(&rendered), back, "{rendered:?}");
    assert_round_trip(&rendered);
}

#[test]
fn test_stacked_delimiters_after_a_word_keep_their_marks() {
    let content = to_content("alpha***x***");
    assert_eq!(
        content,
        json!([para(json!([
            text("alpha"),
            marked("x", json!([{"type": "strong"}, {"type": "em"}]))
        ]))])
    );
    assert_adf_stable(content, "alpha***x***");
    assert_round_trip("alpha***x***");
    assert_round_trip("alpha***x* y**");
    assert_round_trip("alpha***x** y*");
}

#[test]
fn test_punctuation_bold_after_a_word_drops_the_bold() {
    // `a**.**` would re-parse as literal asterisks, and no markdown form
    // can open emphasis between a word character and punctuation.
    assert_lossy(
        json!([para(json!([text("a"), marked(".", strong())]))]),
        "a.",
        json!([para(json!([text("a.")]))]),
    );
    assert_lossy(
        json!([para(json!([marked("x.", em()), text("b")]))]),
        "x.b",
        json!([para(json!([text("x.b")]))]),
    );
    // Only the mark that cannot be written is lost.
    assert_lossy(
        json!([para(json!([
            marked("x", strong()),
            text(" a"),
            marked(".", strong())
        ]))]),
        "**x** a.",
        json!([para(json!([marked("x", strong()), text(" a.")]))]),
    );
}

#[test]
fn test_text_left_plain_is_joined_before_escaping() {
    // Written apart, `1` and `.` would start an ordered list.
    assert_lossy(
        json!([para(json!([text("1"), marked(".", strong())]))]),
        "1\\.",
        json!([para(json!([text("1.")]))]),
    );
}

#[test]
fn test_dropping_emphasis_keeps_the_link() {
    let href = json!({"type": "link", "attrs": {"href": "https://e.com/l"}});
    assert_lossy(
        json!([para(json!([
            marked("a", json!([href.clone()])),
            marked(".", json!([{"type": "strong"}, href.clone()]))
        ]))]),
        "[a.](https://e.com/l)",
        json!([para(json!([marked("a.", json!([href]))]))]),
    );
}

#[test]
fn test_out_of_rounds_drops_every_mark() {
    let nodes = [
        text("a"),
        marked(".", strong()),
        text(" "),
        marked("x", em()),
    ];
    assert_eq!(render_within(&nodes, Mode::Paragraph, 0), "a. x");
    assert_eq!(render_within(&nodes, Mode::Paragraph, 1), "a. *x*");
    assert_eq!(render_within(&nodes, Mode::Heading, 1), "a. *x*");
    assert_eq!(render_within(&nodes, Mode::Cell, 1), "a. *x*");
}

#[test]
fn test_many_unwritable_marks_render_quickly_and_plain() {
    let mut inline = Vec::new();
    for _ in 0..500 {
        inline.push(text("a"));
        inline.push(marked(".", strong()));
    }
    let rendered = from_content(json!([para(Value::Array(inline))]));
    assert_eq!(rendered, "a.".repeat(500));
}

#[test]
fn test_bold_ending_in_punctuation_before_a_card() {
    let content = to_content("**x****ENG-12**");
    assert_eq!(content[0]["content"][0], marked("x****", strong()));
    assert_round_trip("**x****ENG-12**");
    assert_adf_stable(
        json!([para(json!([marked("x.", strong()), card(U7)]))]),
        &format!("**x.**{}", explicit(U7)),
    );
}

#[test]
fn test_card_before_bold_punctuation() {
    // A heading in a quote becomes bold text, split by its card.
    assert_round_trip("> # OPS-3! é");
    assert_round_trip("OPS-3**! é**");
    assert_adf_stable(
        json!([para(json!([card(U7), marked("! é", strong())]))]),
        &format!("{}**! é**", explicit(U7)),
    );
}

#[test]
fn test_working_forms_are_unchanged() {
    for markdown in [
        "**_x_**",
        "a **_x_** b",
        "**a**_b_",
        "**a*b***_c_",
        "intra**word**bold and in*tra*word",
        "x~~.~~ and a~~x~~b",
    ] {
        let rendered = from_content(to_content(markdown));
        assert_eq!(rendered, markdown);
        assert_round_trip(markdown);
    }
}

#[test]
fn test_unmarked_paragraphs_are_not_reparsed_into_marks() {
    // Escaped delimiters stay text.
    let doc = markdown_to_adf("\\*\\*a\\*\\* and \\_b\\_", SITE, &projects());
    assert_eq!(
        doc["content"],
        json!([para(json!([text("**a** and _b_")]))])
    );
    assert_round_trip("\\*\\*a\\*\\* and \\_b\\_");
}
