//! The bracketed stand-ins for status lozenges, attachments and dates: kept
//! as `[DONE]` where markdown reads them as text, escaped where what follows
//! would make them a link or a link reference definition.

use serde_json::{Value, json};

use super::card_neighbours::{U7, card, explicit};
use super::{assert_round_trip, from_content, marked, para, text, to_content};

fn status(label: &str) -> Value {
    json!({"type": "status", "attrs": {"text": label, "color": "green"}})
}

fn media(name: &str) -> Value {
    json!({"type": "mediaInline", "attrs": {"id": "abc", "__fileName": name}})
}

fn no_date() -> Value {
    json!({"type": "date"})
}

/// `inline` renders as `markdown`, which converts to one paragraph of
/// plain `back` text, and is a fixed point from there.
fn assert_text(inline: Value, markdown: &str, back: &str) {
    let rendered = from_content(json!([para(inline)]));
    assert_eq!(rendered, markdown);
    assert_eq!(to_content(&rendered), json!([para(json!([text(back)]))]));
    assert_round_trip(&rendered);
}

#[test]
fn test_status_before_parentheses_is_not_a_link() {
    assert_text(
        json!([status("done"), text("(https://e.com)")]),
        "\\[DONE\\](https://e.com)",
        "[DONE](https://e.com)",
    );
    assert_text(
        json!([text("x "), status("done"), text("(y)")]),
        "x \\[DONE\\](y)",
        "x [DONE](y)",
    );
}

#[test]
fn test_attachment_before_parentheses_is_not_a_link() {
    assert_text(
        json!([media("x.png"), text("(https://e.com)")]),
        "\\[attachment: x.png\\](https://e.com)",
        "[attachment: x.png](https://e.com)",
    );
}

#[test]
fn test_date_without_a_timestamp_before_parentheses_is_not_a_link() {
    assert_text(
        json!([no_date(), text("(x)")]),
        "\\[date\\](x)",
        "[date](x)",
    );
}

#[test]
fn test_label_before_a_bracket_is_not_a_reference() {
    assert_text(json!([status("a"), status("b")]), "\\[A\\][B]", "[A][B]");
    let link = json!([{"type": "link", "attrs": {"href": "https://e.com/l"}}]);
    let rendered = from_content(json!([para(json!([
        status("a"),
        marked("l", link.clone())
    ]))]));
    assert_eq!(rendered, "\\[A\\][l](https://e.com/l)");
    assert_eq!(
        to_content(&rendered),
        json!([para(json!([text("[A]"), marked("l", link)]))])
    );
    assert_round_trip(&rendered);
    // A card in its explicit form starts with `[` too.
    let rendered = from_content(json!([para(json!([status("a"), card(U7), text("x")]))]));
    assert_eq!(rendered, format!("\\[A\\]{}x", explicit(U7)));
    assert_round_trip(&rendered);
}

#[test]
fn test_label_and_colon_starting_a_paragraph_is_not_a_definition() {
    // `[DONE]: https://e.com` would define a link and render nothing.
    assert_text(
        json!([status("done"), text(": https://e.com")]),
        "\\[DONE\\]: https://e.com",
        "[DONE]: https://e.com",
    );
    assert_text(
        json!([media("a"), text(":b")]),
        "\\[attachment: a\\]:b",
        "[attachment: a]:b",
    );
    // Inside a quote or list item a paragraph starts the same way.
    for wrap in ["> ", "- "] {
        let rendered = format!("{wrap}\\[DONE\\]: x");
        assert_round_trip(&rendered);
        let back = from_content(to_content(&rendered));
        assert_eq!(back, rendered);
    }
}

#[test]
fn test_labels_elsewhere_keep_their_brackets() {
    for (inline, markdown) in [
        (json!([status("done"), text(" (x)")]), "[DONE] (x)"),
        (
            json!([text("x "), status("done"), text(": y")]),
            "x [DONE]: y",
        ),
        (json!([status("done"), text(".")]), "[DONE]."),
        (json!([status("done")]), "[DONE]"),
        (
            json!([media("a"), media("b")]),
            "[attachment: a] [attachment: b]",
        ),
        (json!([status("done"), text("\\(x)")]), "[DONE]\\\\(x)"),
        (json!([status("done"), text("[x]")]), "[DONE]\\[x\\]"),
    ] {
        let rendered = from_content(json!([para(inline)]));
        assert_eq!(rendered, markdown);
        assert_round_trip(&rendered);
    }
}

#[test]
fn test_brackets_inside_labels_stay_escaped() {
    assert_text(
        json!([status("a]b"), text("(x)")]),
        "\\[A\\]B\\](x)",
        "[A]B](x)",
    );
    assert_text(
        json!([media("[x].png"), text("(y)")]),
        "\\[attachment: \\[x\\].png\\](y)",
        "[attachment: [x].png](y)",
    );
    assert_text(json!([status("a(b)")]), "[A(B)]", "[A(B)]");
}

#[test]
fn test_headings_and_cells_escape_labels_too() {
    let heading = json!([{"type": "heading", "attrs": {"level": 2},
        "content": [status("done"), text("(x)")]}]);
    let rendered = from_content(heading);
    assert_eq!(rendered, "## \\[DONE\\](x)");
    assert_round_trip(&rendered);
    // Only a paragraph can start a definition.
    let heading = json!([{"type": "heading", "attrs": {"level": 2},
        "content": [status("done"), text(": x")]}]);
    assert_eq!(from_content(heading), "## [DONE]: x");
    let rendered = "| a |\n| --- |\n| \\[DONE\\](x) |";
    assert_round_trip(rendered);
    assert_eq!(from_content(to_content(rendered)), rendered);
}

#[test]
fn test_bang_before_a_label_is_escaped() {
    assert_text(
        json!([text("Done!"), status("x"), text("(y)")]),
        "Done\\!\\[X\\](y)",
        "Done![X](y)",
    );
}

#[test]
fn test_escaped_labels_beside_emphasis() {
    let strong = json!([{"type": "strong"}]);
    // The escapes go in after the emphasis is written; the re-parse check
    // still finds each text where it was written.
    let content = json!([para(json!([
        marked("x", strong.clone()),
        status("a"),
        text("(y) "),
        marked("z", strong.clone())
    ]))]);
    let rendered = from_content(content);
    assert_eq!(rendered, "**x**\\[A\\](y) **z**");
    assert_eq!(
        to_content(&rendered),
        json!([para(json!([
            marked("x", strong.clone()),
            text("[A](y) "),
            marked("z", strong.clone())
        ]))])
    );
    assert_round_trip(&rendered);
    // A mark no form can write after an escaped label is still dropped.
    assert_text(
        json!([status("a"), text("(y) a"), marked(".", strong.clone())]),
        "\\[A\\](y) a.",
        "[A](y) a.",
    );
    // Delimiters right after a label are not link syntax.
    let rendered = from_content(json!([para(json!([status("a"), marked("(y)", strong)]))]));
    assert_eq!(rendered, "[A]**(y)**");
    assert_round_trip(&rendered);
}
