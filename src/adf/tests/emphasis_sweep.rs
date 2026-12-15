//! Sweeps marked text against every kind of neighbour: each document renders
//! to markdown that re-parses without stray delimiters, keeps every mark
//! markdown can express there, only ever loses marks (never text), and is a
//! fixed point after one round.

use serde_json::{Value, json};

use super::card_neighbours::{U7, card};
use super::{SITE, assert_valid, from_content, marked, para, projects, text};
use crate::adf::inline_md::fallbacks;
use crate::adf::markdown_to_adf;

const MARKS: [&[&str]; 7] = [
    &["strong"],
    &["em"],
    &["strike"],
    &["strong", "em"],
    &["strong", "strike"],
    &["em", "strike"],
    &["strong", "em", "strike"],
];

const CORES: [&str; 7] = ["x", ".", "x.", ".x", "x y", "!x!", "é"];

/// A neighbour: its nodes, and whether markdown sees a word character at
/// the edge touching the marked text (which emphasis cannot open or close
/// against when the marked text has punctuation there).
struct Side {
    nodes: Vec<Value>,
    word_edge: bool,
    /// Plain neighbours only; marked ones are checked for safety alone.
    plain: bool,
}

fn side(nodes: Vec<Value>, word_edge: bool) -> Side {
    Side {
        nodes,
        word_edge,
        plain: true,
    }
}

fn code(s: &str) -> Value {
    marked(s, json!([{"type": "code"}]))
}

fn neighbours(left: bool) -> Vec<Side> {
    let brk = json!({"type": "hardBreak"});
    // Text that touches the marked text on this side.
    let touching = |s: &str| {
        if left {
            vec![text(&format!("z{s}"))]
        } else {
            vec![text(&format!("{s}z"))]
        }
    };
    let mut sides = vec![
        side(vec![], false),
        side(touching("a"), true),
        side(touching("."), false),
        side(touching(" "), false),
        side(touching("é"), true),
        side(vec![card(U7)], false),
        side(vec![code("c")], false),
        side(
            if left {
                vec![text("z"), brk]
            } else {
                vec![brk, text("z")]
            },
            false,
        ),
    ];
    for marks in [json!([{"type": "em"}]), json!([{"type": "strike"}])] {
        for s in ["a", "."] {
            sides.push(Side {
                nodes: vec![marked(s, marks.clone())],
                word_edge: s == "a",
                plain: false,
            });
        }
    }
    sides
}

/// Each character of a paragraph with its marks, and cards, breaks and
/// code as single tokens.
fn chars(content: &Value) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let inline = content[0]["content"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for node in inline {
        let marks: Vec<String> = node["marks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| m["type"].as_str().unwrap_or("").to_string())
            .collect();
        match node["type"].as_str() {
            Some("text") if marks.iter().any(|m| m == "code") => {
                out.push((format!("code:{}", node["text"]), vec![]));
            }
            Some("text") => {
                for c in node["text"].as_str().unwrap_or("").chars() {
                    out.push((c.to_string(), marks.clone()));
                }
            }
            _ => out.push((node.to_string(), vec![])),
        }
    }
    out
}

fn convert(markdown: &str) -> Value {
    let doc = markdown_to_adf(markdown, SITE, &projects());
    assert_valid(&doc);
    doc["content"].clone()
}

/// What is wrong with the rendering of `left`, `core` marked with `marks`,
/// then `right`, if anything. Marks are lost only where markdown cannot
/// write them:
/// - punctuation-edged emphasis against a word character (`a**.**`), which
///   cannot open or close;
/// - strike with other marks right before a word character, where the outer
///   of the two closing runs follows the inner run's punctuation. Strike is
///   the mark kept there.
fn check(left: &Side, core: &str, marks: &[&str], right: &Side) -> Option<String> {
    let mut inline = left.nodes.clone();
    let mark_nodes = marks.iter().map(|m| json!({"type": m})).collect();
    inline.push(marked(core, Value::Array(mark_nodes)));
    inline.extend(right.nodes.iter().cloned());
    let content = json!([para(Value::Array(inline))]);
    let rendered = from_content(content.clone());
    let back = convert(&rendered);
    let (want, got) = (chars(&content), chars(&back));
    let lost_only = want.len() == got.len()
        && want
            .iter()
            .zip(&got)
            .all(|((wc, wm), (gc, gm))| wc == gc && gm.iter().all(|m| wm.contains(m)));
    let fixed = from_content(back.clone()) == rendered && convert(&rendered) == back;
    let punct_edge = (left.word_edge && !core.starts_with(char::is_alphanumeric))
        || (right.word_edge && !core.ends_with(char::is_alphanumeric));
    let strike_closes_with_more = right.word_edge && marks.len() > 1 && marks.contains(&"strike");
    let mut expected = want.clone();
    if strike_closes_with_more {
        let at = chars(&json!([para(Value::Array(left.nodes.clone()))])).len();
        for (_, m) in &mut expected[at..at + core.chars().count()] {
            *m = vec!["strike".to_string()];
        }
    }
    let as_expected = punct_edge || !left.plain || !right.plain || got == expected;
    (!lost_only || !fixed || !as_expected).then(|| {
        format!(
            "{content}\n  -> {rendered:?}\n  -> {back}\n  lost_only={lost_only} fixed={fixed} as_expected={as_expected}"
        )
    })
}

#[test]
fn test_marked_text_beside_every_neighbour() {
    let mut failures = Vec::new();
    let mut cases = 0;
    let before = fallbacks();
    for marks in MARKS {
        for core in CORES {
            for left in neighbours(true) {
                for right in neighbours(false) {
                    cases += 1;
                    failures.extend(check(&left, core, marks, &right));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {cases} cases wrong:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(
        fallbacks() - before,
        0,
        "renderings that dropped every mark"
    );
}
