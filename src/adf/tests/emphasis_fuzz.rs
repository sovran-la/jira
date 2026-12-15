//! Seeded random inline content with every mark combination, in every
//! block that holds inline content: the rendered markdown never gains or
//! loses text (no stray delimiters) and only ever loses marks. It is a
//! fixed point after at most two rounds: whitespace-only text left inside
//! delimiters (a heading's break, a marked space) is moved out of its marks
//! by markdown → ADF, and only then renders the same.

use serde_json::{Value, json};

use super::card_neighbours::{U7, card};
use super::generated::Rng;
use super::{SITE, assert_valid, from_content, marked, projects};
use crate::adf::inline_md::fallbacks;
use crate::adf::markdown_to_adf;

const SEED: u64 = 0x5EED_E3F4_2026_1214;
const CASES: usize = 6000;

/// Text without anything markdown → ADF turns into other nodes (keys,
/// browse URLs), so every character is still text after a round trip.
const TEXTS: &[&str] = &[
    "a", "x y", ".", "!", "é", " ", "a.", ".a", "*", "_", "~", "**", "(", ")", "[", "]", "1",
    "a_b", "😀", "\u{a0}",
];

fn node(rng: &mut Rng) -> Value {
    match rng.below(10) {
        0 => card(U7),
        1 => json!({"type": "hardBreak"}),
        2 => marked(rng.pick(&["c", "`", " c "]), json!([{"type": "code"}])),
        _ => {
            let mut marks = Vec::new();
            for name in ["strong", "em", "strike"] {
                if rng.below(2) == 0 {
                    marks.push(json!({"type": name}));
                }
            }
            if rng.below(8) == 0 {
                marks.push(json!({"type": "link", "attrs": {"href": "https://e.com/l"}}));
            }
            let text = rng.pick(TEXTS);
            if marks.is_empty() {
                json!({"type": "text", "text": text})
            } else {
                marked(text, Value::Array(marks))
            }
        }
    }
}

/// `inline` in each block kind that holds inline content.
fn blocks(inline: Value) -> [Value; 5] {
    let para = json!({"type": "paragraph", "content": inline});
    [
        json!([para]),
        json!([{"type": "heading", "attrs": {"level": 2}, "content": inline}]),
        json!([{"type": "table", "content": [{"type": "tableRow", "content": [
            {"type": "tableHeader", "content": [para]}
        ]}]}]),
        json!([{"type": "bulletList", "content": [{"type": "listItem", "content": [para]}]}]),
        json!([{"type": "blockquote", "content": [para]}]),
    ]
}

/// Every text character in document order with its delimiter marks, and
/// every other leaf node as one token. Break tokens are left out: a heading
/// or a table cell writes them as spaces or `<br>`.
fn tokens(node: &Value, out: &mut Vec<(String, Vec<String>)>) {
    match node["type"].as_str() {
        Some("text") => {
            let mut marks: Vec<String> = node["marks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| m["type"].as_str())
                .filter(|m| matches!(*m, "strong" | "em" | "strike"))
                .map(String::from)
                .collect();
            marks.sort();
            for c in node["text"].as_str().unwrap_or("").chars() {
                if !c.is_whitespace() {
                    out.push((c.to_string(), marks.clone()));
                }
            }
        }
        Some("hardBreak") => {}
        Some("inlineCard") => out.push((node.to_string(), vec![])),
        _ => {
            let children = node["content"].as_array().or(node.as_array());
            for child in children.into_iter().flatten() {
                tokens(child, out);
            }
        }
    }
}

fn tokens_of(content: &Value) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    tokens(content, &mut out);
    out
}

/// Whether `got` is `want` with, at most, some marks removed.
fn loses_only_marks(want: &[(String, Vec<String>)], got: &[(String, Vec<String>)]) -> bool {
    want.len() == got.len()
        && want
            .iter()
            .zip(got)
            .all(|((wc, wm), (gc, gm))| wc == gc && gm.iter().all(|m| wm.contains(m)))
}

fn is_code(node: &Value) -> bool {
    node["marks"][0]["type"] == "code"
}

fn convert(markdown: &str) -> Value {
    let doc = markdown_to_adf(markdown, SITE, &projects());
    assert_valid(&doc);
    doc["content"].clone()
}

#[test]
fn test_random_marked_inline_content_loses_only_marks() {
    let mut rng = Rng::new(SEED);
    let mut lossy = 0;
    let before = fallbacks();
    for case in 0..CASES {
        let count = 1 + rng.below(6);
        let mut nodes: Vec<Value> = Vec::new();
        while nodes.len() < count {
            let next = node(&mut rng);
            // Adjacent code spans re-parse as one, apart from delimiters.
            if !(is_code(&next) && nodes.last().is_some_and(is_code)) {
                nodes.push(next);
            }
        }
        let inline = Value::Array(nodes);
        for content in blocks(inline) {
            let rendered = from_content(content.clone());
            let back = convert(&rendered);
            let again = from_content(back.clone());
            let back_again = convert(&again);
            let settled = from_content(back_again.clone()) == again
                && convert(&from_content(back_again.clone())) == back_again;
            let (want, got) = (tokens_of(&content), tokens_of(&back));
            assert!(
                loses_only_marks(&want, &got)
                    && loses_only_marks(&want, &tokens_of(&back_again))
                    && settled,
                "case {case} (seed {SEED:#x}): {content}\n--- rendered ---\n{rendered}\n--- back ---\n{back}\n--- again ---\n{again}"
            );
            lossy += usize::from(want != got);
        }
    }
    // Guards the generator: most content keeps its marks, but the risky
    // neighbours do come up.
    assert!(lossy > 0 && lossy < CASES, "{lossy} lossy of {}", CASES * 5);
    // Dropping every mark in a paragraph is only for running out of rounds,
    // which this content never does.
    assert_eq!(
        fallbacks() - before,
        0,
        "renderings that dropped every mark"
    );
}
