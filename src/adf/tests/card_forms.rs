//! Cards next to other cards and inline nodes, cards with a query or
//! fragment or on other hosts, and cards in headings and table cells.

use serde_json::{Value, json};

use super::card_neighbours::{U7, U8, assert_renders, assert_stable, card, explicit};
use super::fixed_point::assert_adf_stable;
use super::{marked, para, text};

#[test]
fn test_cards_with_query_or_fragment() {
    for url in [
        "https://acme.atlassian.net/browse/ENG-7?focusedCommentId=1",
        "https://acme.atlassian.net/browse/ENG-7#c",
    ] {
        assert_stable(
            json!([card(url), text("x")]),
            &format!("{}x", explicit(url)),
        );
        assert_stable(
            json!([text("x"), card(url)]),
            &format!("x{}", explicit(url)),
        );
        // A URL ending at whitespace, punctuation or the paragraph end is
        // still written bare.
        assert_stable(json!([card(url), text(" x")]), &format!("{url} x"));
        assert_stable(json!([card(url), text(".")]), &format!("{url}."));
        assert_stable(json!([card(url)]), url);
        // Punctuation the URL would swallow, because a word follows.
        assert_stable(
            json!([card(url), text(".x")]),
            &format!("{}.x", explicit(url)),
        );
    }
}

#[test]
fn test_cards_ending_in_characters_a_bare_url_would_drop() {
    // A bare URL token stops before trailing `.,:;!?')]}`, so these always
    // take the explicit form, even where nothing follows.
    let base = "https://acme.atlassian.net/browse/ENG-7";
    let strong = json!([{"type": "strong"}]);
    for (query, written) in [
        ("?x=1)", format!("[{base}?x=1)](<{base}?x=1)>)")),
        ("?x=!", format!("[{base}?x=!]({base}?x=!)")),
        ("?a=(b)", format!("[{base}?a=(b)](<{base}?a=(b)>)")),
        ("?x=[y]", format!("[{base}?x=\\[y\\]]({base}?x=[y])")),
        ("?x=a.", format!("[{base}?x=a.]({base}?x=a.)")),
    ] {
        let url = format!("{base}{query}");
        assert_stable(json!([card(&url)]), &written);
        assert_stable(
            json!([card(&url), marked("x", strong.clone())]),
            &format!("{written}**x**"),
        );
        assert_stable(
            json!([card(&url), {"type": "hardBreak"}, text("x")]),
            &format!("{written}\\\nx"),
        );
        assert_stable(json!([card(&url), text(" x")]), &format!("{written} x"));
    }
}

#[test]
fn test_cards_on_other_hosts() {
    // Markdown → ADF only makes cards for the configured site, so these
    // come back as links: the URL survives intact.
    let other = "https://other.atlassian.net/browse/OPS-9";
    let link = |url: &str| marked(url, json!([{"type": "link", "attrs": {"href": url}}]));
    assert_renders(
        json!([card(other), text("x")]),
        &format!("{}x", explicit(other)),
        json!([link(other), text("x")]),
    );
    // Not a browse URL: an autolink, which re-parses as the same link.
    let wiki = "https://acme.atlassian.net/wiki/spaces/X";
    assert_renders(
        json!([card(wiki), text("x")]),
        &format!("<{wiki}>x"),
        json!([link(wiki), text("x")]),
    );
    assert_renders(
        json!([text("x"), card(wiki)]),
        &format!("x<{wiki}>"),
        json!([text("x"), link(wiki)]),
    );
}

#[test]
fn test_adjacent_cards() {
    assert_stable(
        json!([card(U7), card(U8)]),
        &format!("{}{}", explicit(U7), explicit(U8)),
    );
    assert_stable(json!([card(U7), text(" "), card(U8)]), "ENG-7 ENG-8");
    assert_stable(json!([card(U7), text(","), card(U8)]), "ENG-7,ENG-8");
}

#[test]
fn test_other_inline_nodes_next_to_a_card() {
    // A mention or date renders as text a bare key would run into.
    let date = json!({"type": "date", "attrs": {"timestamp": "1700000000000"}});
    assert_renders(
        json!([card(U7), date]),
        &format!("{}2023-11-14", explicit(U7)),
        json!([card(U7), text("2023-11-14")]),
    );
    let mention = json!({"type": "mention", "attrs": {"text": "@Bob"}});
    assert_renders(
        json!([mention, card(U7)]),
        &format!("@Bob{}", explicit(U7)),
        json!([text("@Bob"), card(U7)]),
    );
}

#[test]
fn test_bang_before_an_explicit_card_is_not_an_image() {
    assert_stable(
        json!([text("Done!"), card(U7), text("x")]),
        &format!("Done\\!{}x", explicit(U7)),
    );
    // A bare key after `!` needs no escape.
    assert_stable(json!([text("Done!"), card(U7)]), "Done!ENG-7");
}

#[test]
fn test_cards_in_headings_and_table_cells() {
    let heading =
        json!([{"type": "heading", "attrs": {"level": 2}, "content": [card(U7), text("x")]}]);
    assert_adf_stable(heading, &format!("## {}x", explicit(U7)));
    let cell = |content: Value| json!({"type": "tableCell", "content": [para(content)]});
    let header = json!({"type": "tableHeader", "content": [para(json!([text("h")]))]});
    let table = json!([{"type": "table", "content": [
        {"type": "tableRow", "content": [header]},
        {"type": "tableRow", "content": [cell(json!([card(U7), text("x")]))]},
    ]}]);
    assert_adf_stable(table, &format!("| h |\n| --- |\n| {}x |", explicit(U7)));
}
