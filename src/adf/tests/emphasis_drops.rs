//! Which marks are dropped when a rendering would not re-parse: only those
//! blamed for the misread, never every mark in the paragraph while rounds
//! remain.

use serde_json::{Value, json};

use super::{from_content, marked, para, text, to_content};
use crate::adf::inline_items::{Item, Marks};
use crate::adf::inline_md::{Mode, Style, fallbacks, render_within};
use crate::adf::inline_writer::write;
use crate::adf::reparse::misread;

fn mark(name: &str) -> Value {
    json!([{"type": name}])
}

#[test]
fn test_a_gained_strike_drops_only_the_strike_that_paired_across_it() {
    // `~~\]~~x y~~:~~` re-parses with a strike over `x y`, which carries no
    // mark of its own. The strikes on either side paired across it; the
    // bold and italic elsewhere have nothing to do with it.
    let content = json!([para(json!([
        marked("Important", mark("strong")),
        text(" and "),
        marked("later", mark("em")),
        text(" see "),
        marked("]", mark("strike")),
        text("x y"),
        marked(":", mark("strike")),
    ]))]);
    let before = fallbacks();
    let rendered = from_content(content);
    assert_eq!(rendered, "**Important** and *later* see \\]x y:");
    assert_eq!(fallbacks(), before, "dropped every mark");
    let back = to_content(&rendered);
    assert_eq!(
        back,
        json!([para(json!([
            marked("Important", mark("strong")),
            text(" and "),
            marked("later", mark("em")),
            text(" see ]x y:"),
        ]))])
    );
    assert_eq!(from_content(back), rendered);
}

#[test]
fn test_a_delimiter_read_as_literal_text_is_blamed_on_its_item() {
    // The first style writes `**~~é*(*~~**_._`, and the parser leaves some
    // of its runs as literal text. Blaming each literal run on the item it
    // was written for, as well as the text that came back wrong, is what
    // keeps the italic on `.`; without it this renders `é(.`.
    let content = json!([para(json!([
        marked("é", json!([{"type": "strong"}, {"type": "strike"}])),
        marked(
            "(",
            json!([{"type": "strong"}, {"type": "em"}, {"type": "strike"}])
        ),
        marked(".", mark("em")),
    ]))]);
    let rendered = from_content(content);
    assert_eq!(rendered, "é(*.*");
    assert_eq!(
        to_content(&rendered),
        json!([para(json!([text("é("), marked(".", mark("em"))]))])
    );
}

fn item(text: &str, marks: Marks, at: usize) -> Item {
    Item::Text {
        text: text.to_string(),
        marks,
        link: None,
        origin: Some(vec![at]),
    }
}

const STRIKE: Marks = Marks {
    strong: false,
    em: false,
    strike: true,
};

#[test]
fn test_a_gained_mark_is_blamed_on_the_delimiters_that_paired_across_it() {
    let items = [
        item("]", STRIKE, 0),
        item("x y", Marks::default(), 1),
        item(":", STRIKE, 2),
    ];
    let written = write(&items, Mode::Paragraph, Style::ALL[0]);
    assert_eq!(written.out, "~~\\]~~x y~~:~~");
    let bad = misread(&written.out, &written.texts, &written.delimiters);
    // `x y` lost nothing it had, so nothing it carries is to blame.
    assert_eq!(bad.lost, vec![(1, Marks::default())]);
    assert_eq!(bad.paired, vec![(0, STRIKE), (2, STRIKE)]);
}

#[test]
fn test_text_written_as_it_reads_has_nothing_to_blame() {
    let items = [item("a", STRIKE, 0), item(" b", Marks::default(), 1)];
    let written = write(&items, Mode::Paragraph, Style::ALL[0]);
    assert_eq!(written.out, "~~a~~ b");
    assert!(misread(&written.out, &written.texts, &written.delimiters).is_empty());
}

#[test]
fn test_only_running_out_of_rounds_drops_every_mark() {
    let nodes = [
        text("a"),
        marked(".", mark("strong")),
        text(" "),
        marked("x", mark("em")),
    ];
    let before = fallbacks();
    assert_eq!(render_within(&nodes, Mode::Paragraph, 8), "a. *x*");
    assert_eq!(fallbacks(), before);
    assert_eq!(render_within(&nodes, Mode::Paragraph, 0), "a. x");
    assert_eq!(fallbacks(), before + 1);
}
