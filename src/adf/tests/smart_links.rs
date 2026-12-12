//! Issue keys and browse URLs → `inlineCard`, and cards → keys.

use serde_json::{Value, json};

use super::{SITE, card, projects, text, to_content};
use crate::adf::smart_links::{Piece, Site, browse_key, split};
use crate::adf::{adf_to_markdown, markdown_to_adf};

fn site() -> Site {
    Site::parse(SITE).unwrap().with_projects(&projects())
}

fn url(key: &str) -> String {
    format!("{SITE}/browse/{key}")
}

/// The keys (or card URLs) found in `text`, in order.
fn cards(text: &str) -> Vec<String> {
    split(text, Some(&site()), None, None)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Card(url) => Some(url),
            Piece::Text(_) => None,
        })
        .collect()
}

#[test]
fn test_issue_key_boundaries() {
    let cases: &[(&str, &[&str])] = &[
        ("ENG-12", &["ENG-12"]),
        ("ENG-12 at start", &["ENG-12"]),
        ("at end ENG-12", &["ENG-12"]),
        ("ENG-12.", &["ENG-12"]),
        (
            "ENG-12, OPS-3; X1-2: Y_Z-9!",
            &["ENG-12", "OPS-3", "X1-2", "Y_Z-9"],
        ),
        ("(ENG-12)", &["ENG-12"]),
        ("[ENG-12]", &["ENG-12"]),
        ("\"ENG-12\"", &["ENG-12"]),
        ("'ENG-12'", &["ENG-12"]),
        ("ENG-12?", &["ENG-12"]),
        ("#ENG-12", &["ENG-12"]),
        ("ENG-12-fix", &["ENG-12"]),
        ("ENG-1/ENG-2", &["ENG-1"]),
        ("ENG-0", &["ENG-0"]),
        ("é ENG-1", &["ENG-1"]),
        // Not keys.
        ("eng-12", &[]),
        ("Eng-12", &[]),
        ("ENG-", &[]),
        ("ENG-x", &[]),
        ("-12", &[]),
        ("123-45", &[]),
        ("1ENG-2", &[]),
        ("ENG-12x", &[]),
        ("ENG-12_", &[]),
        ("xENG-12", &[]),
        ("_ENG-12", &[]),
        ("x-ENG-12", &[]),
        ("feature/ENG-12", &[]),
        ("éENG-12", &[]),
        ("ENG-12é", &[]),
        ("ENG 12", &[]),
        ("ENG--12", &[]),
    ];
    for (input, keys) in cases {
        let expected: Vec<String> = keys.iter().map(|k| url(k)).collect();
        assert_eq!(cards(input), expected, "{input:?}");
    }
}

#[test]
fn test_neighbours_outside_the_text_count() {
    let s = site();
    assert_eq!(
        split("ENG-1", Some(&s), Some('x'), None),
        vec![Piece::Text("ENG-1")]
    );
    assert_eq!(
        split("ENG-1", Some(&s), None, Some('x')),
        vec![Piece::Text("ENG-1")]
    );
    assert_eq!(
        split("ENG-1", Some(&s), Some(' '), Some('.')),
        vec![Piece::Card(url("ENG-1"))]
    );
    assert_eq!(
        split("ENG-1", Some(&s), Some('-'), None),
        vec![Piece::Text("ENG-1")]
    );
}

#[test]
fn test_browse_urls() {
    let cases: &[(&str, &[&str])] = &[
        (
            "https://acme.atlassian.net/browse/ENG-1",
            &["https://acme.atlassian.net/browse/ENG-1"],
        ),
        (
            "http://acme.atlassian.net/browse/ENG-1",
            &["https://acme.atlassian.net/browse/ENG-1"],
        ),
        (
            "HTTPS://ACME.atlassian.NET/browse/ENG-1",
            &["https://acme.atlassian.net/browse/ENG-1"],
        ),
        (
            "see https://acme.atlassian.net/browse/ENG-1?focusedCommentId=5.",
            &["https://acme.atlassian.net/browse/ENG-1?focusedCommentId=5"],
        ),
        (
            "(https://acme.atlassian.net/browse/ENG-1#x)",
            &["https://acme.atlassian.net/browse/ENG-1#x"],
        ),
        // Another site: plain text, and the key inside is not linked either.
        ("https://other.atlassian.net/browse/ENG-1", &[]),
        ("https://acme.atlassian.net.evil.com/browse/ENG-1", &[]),
        ("https://user@acme.atlassian.net/browse/ENG-1", &[]),
        // Not a browse path.
        ("https://acme.atlassian.net/browse/ENG-1/extra", &[]),
        ("https://acme.atlassian.net/browse/eng-1", &[]),
        ("https://acme.atlassian.net/jira/ENG-1", &[]),
        ("https://acme.atlassian.net/browse/ENG-1x", &[]),
        ("ftp://acme.atlassian.net/browse/ENG-1", &[]),
        ("xhttps://acme.atlassian.net/browse/ENG-1", &[]),
        ("https://", &[]),
        (
            "https://e.com/ENG-1 then ENG-2",
            &["https://acme.atlassian.net/browse/ENG-2"],
        ),
    ];
    for (input, urls) in cases {
        let expected: Vec<String> = urls.iter().map(|u| u.to_string()).collect();
        assert_eq!(cards(input), expected, "{input:?}");
    }
}

#[test]
fn test_split_keeps_the_text_around_cards() {
    let s = site();
    assert_eq!(
        split(
            "a ENG-1, https://acme.atlassian.net/browse/OPS-2.",
            Some(&s),
            None,
            None
        ),
        vec![
            Piece::Text("a "),
            Piece::Card(url("ENG-1")),
            Piece::Text(", "),
            Piece::Card(url("OPS-2")),
            Piece::Text("."),
        ]
    );
    assert_eq!(split("", Some(&s), None, None), vec![]);
    assert_eq!(split("ENG-1", None, None, None), vec![Piece::Text("ENG-1")]);
}

#[test]
fn test_site_parsing() {
    let base = |s: &str| {
        Site::parse(s)
            .map(|site| split("ENG-1", Some(&site.with_projects(&projects())), None, None))
    };
    let card = Some(vec![Piece::Card(url("ENG-1"))]);
    assert_eq!(base("https://acme.atlassian.net"), card);
    assert_eq!(base("https://acme.atlassian.net/"), card);
    assert_eq!(base("  acme.atlassian.net  "), card);
    assert_eq!(base("https://ACME.atlassian.net/jira/boards?x=1"), card);
    assert_eq!(
        base("http://jira.example.com:8080"),
        Some(vec![Piece::Card(
            "http://jira.example.com:8080/browse/ENG-1".to_string()
        )])
    );
    assert_eq!(base(""), None);
    assert_eq!(base("https://"), None);
    assert_eq!(base("not a site"), None);
}

#[test]
fn test_no_site_means_no_smart_links() {
    let doc = markdown_to_adf(
        "ENG-1 https://acme.atlassian.net/browse/ENG-2",
        "",
        &projects(),
    );
    assert_eq!(
        doc["content"],
        json!([{"type": "paragraph", "content": [text("ENG-1 https://acme.atlassian.net/browse/ENG-2")]}])
    );
}

#[test]
fn test_never_inside_code_or_links() {
    for markdown in [
        "`ENG-1`",
        "```\nENG-1 https://acme.atlassian.net/browse/ENG-2\n```",
        "    ENG-1",
        "[ENG-1](https://e.com)",
        "[x](https://e.com/ENG-1)",
        "<https://e.com/ENG-1>",
    ] {
        let content = to_content(markdown).to_string();
        assert!(!content.contains("inlineCard"), "{markdown:?}: {content}");
    }
}

#[test]
fn test_cards_render_as_keys_or_urls() {
    let card_with = |url: &str| json!({"type": "inlineCard", "attrs": {"url": url}});
    let render = |node: Value| adf_to_markdown(&json!([{"type": "paragraph", "content": [node]}]));
    assert_eq!(render(card("ENG-1")), "ENG-1");
    assert_eq!(
        render(card_with("https://other.atlassian.net/browse/OPS-9")),
        "OPS-9"
    );
    assert_eq!(
        render(card_with("http://other.example.com/browse/OPS-9")),
        "OPS-9"
    );
    assert_eq!(
        render(card_with(
            "https://acme.atlassian.net/browse/ENG-1?focusedCommentId=1"
        )),
        "https://acme.atlassian.net/browse/ENG-1?focusedCommentId=1"
    );
    assert_eq!(
        render(card_with("https://acme.atlassian.net/wiki/spaces/X")),
        "https://acme.atlassian.net/wiki/spaces/X"
    );
    assert_eq!(
        render(json!({"type": "inlineCard", "attrs": {"data": {"url": "https://e.com/doc"}}})),
        "https://e.com/doc"
    );
    assert_eq!(render(json!({"type": "inlineCard"})), "");
}

#[test]
fn test_browse_key() {
    assert_eq!(
        browse_key("https://acme.atlassian.net/browse/ENG-1"),
        Some("ENG-1")
    );
    assert_eq!(browse_key(" http://x.y/browse/A_1-22 "), Some("A_1-22"));
    assert_eq!(browse_key("https://x.y/browse/ENG-1?x"), None);
    assert_eq!(browse_key("https://x.y/browse/ENG-1#x"), None);
    assert_eq!(browse_key("https:///browse/ENG-1"), None);
    assert_eq!(browse_key("https://x.y/browse/"), None);
    assert_eq!(browse_key("ENG-1"), None);
}

#[test]
fn test_multibyte_text_near_a_scheme_does_not_panic() {
    // Regression: scheme matching sliced inside a multi-byte character.
    let s = site();
    for input in [
        "abcéxyz",
        "1.xéx1.",
        "httéxyz//",
        "httpséxyz",
        "h\u{1F600}ttp://x",
        "httpé",
        "https:/é",
    ] {
        assert_eq!(
            split(input, Some(&s), None, None),
            vec![Piece::Text(input)],
            "{input:?}"
        );
        assert_eq!(browse_key(input), None, "{input:?}");
    }
    assert_eq!(Site::parse("httpé"), Site::parse("https://httpé"));
}
