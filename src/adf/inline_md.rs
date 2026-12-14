//! ADF inline content → markdown.
//!
//! Inline nodes are flattened into [`Item`]s and written by
//! [`super::inline_writer`]. Whether a delimiter re-parses as emphasis
//! depends on its neighbours: `a**.**` is literal asterisks, because a run
//! between a word character and punctuation cannot open. So each rendering
//! is re-parsed ([`super::reparse`]); when the text would not come back with
//! the marks it was written with, the next delimiter [`Style`] is tried.
//! When none works, the marks that were misread are dropped from their text
//! nodes and the nodes rendered again, so the result never has stray
//! delimiters, and renders the same once converted back. A mark is only
//! dropped where no style could write it: plain `a` then bold `.` becomes
//! `a.`.

use std::borrow::Cow;

use serde_json::Value;

use super::inline_adf;
use super::inline_items::{Item, Marks, flatten, unmark};
use super::inline_writer::write;
use super::reparse;

/// Where the inline content is going, which decides how breaks are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// A paragraph: `\` line breaks and line-start escaping.
    Paragraph,
    /// A heading: one line, so breaks become spaces.
    Heading,
    /// A table cell: one line, so breaks become `<br>`.
    Cell,
}

/// How delimiters are spelled and nested. Each style is a different way to
/// write the same marks; where one would not re-parse, another may.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Style {
    /// Always `*`, even right after another `*`, so delimiters opened
    /// together form one run (`a***x***`, where `a**_x_**` cannot open).
    pub(super) star: bool,
    /// Strike opens outside strong and em (`a~~**.**~~`), since `~~` opens
    /// between a word and punctuation where `*` cannot.
    pub(super) strike_first: bool,
}

impl Style {
    /// Every style, the one used before re-parse checks existed first.
    pub(super) const ALL: [Style; 4] = [
        Style::new(false, false),
        Style::new(true, false),
        Style::new(false, true),
        Style::new(true, true),
    ];

    const fn new(star: bool, strike_first: bool) -> Self {
        Style { star, strike_first }
    }
}

/// Rounds of dropping misread marks before dropping every mark, which caps
/// the work hostile input can cause.
const MAX_ROUNDS: usize = 8;

/// Renders inline ADF nodes as markdown. Never fails; unknown nodes render
/// their text or content.
pub(super) fn render(nodes: &[Value], mode: Mode) -> String {
    render_within(nodes, mode, MAX_ROUNDS)
}

/// [`render`], dropping every mark after `rounds` rounds of dropping
/// misread ones.
pub(super) fn render_within(nodes: &[Value], mode: Mode, rounds: usize) -> String {
    let mut nodes = Cow::Borrowed(nodes);
    for round in 0..=rounds {
        let items = to_items(&nodes);
        let mut misread = None;
        for style in Style::ALL {
            let written = write(&items, mode, style);
            if written.delimiters.is_empty() {
                return written.out;
            }
            let bad = reparse::misread(&written.out, &written.texts, &written.delimiters);
            if bad.is_empty() {
                return written.out;
            }
            misread.get_or_insert(bad);
        }
        // Misread in the first style, which keeps the output closest to
        // what it would have been.
        let drops = marked_origins(&items, misread.unwrap_or_default());
        if round == rounds || drops.is_empty() {
            break;
        }
        unmark_all(nodes.to_mut(), drops);
    }
    let items = to_items(&nodes);
    let all = (0..items.len()).map(|i| (i, Marks::ALL)).collect();
    let drops = marked_origins(&items, all);
    let mut nodes = nodes.into_owned();
    unmark_all(&mut nodes, drops);
    write(&to_items(&nodes), mode, Style::ALL[0]).out
}

/// Drops marks from text nodes, then joins text nodes left with the same
/// marks, as markdown → ADF would: written apart, a `1` and a `.` could
/// start an ordered list.
fn unmark_all(nodes: &mut Vec<Value>, drops: Vec<(Vec<usize>, Marks)>) {
    for (origin, drop) in drops {
        unmark(nodes, &origin, drop);
    }
    *nodes = inline_adf::merge(std::mem::take(nodes));
}

fn to_items(nodes: &[Value]) -> Vec<Item> {
    let mut items = Vec::new();
    flatten(nodes, &mut items, &mut Vec::new());
    trim_breaks(items)
}

/// Where the text items in `drops` came from, with the marks to drop from
/// each, for those that carry any of them.
fn marked_origins(items: &[Item], drops: Vec<(usize, Marks)>) -> Vec<(Vec<usize>, Marks)> {
    drops
        .into_iter()
        .filter_map(|(i, drop)| match &items[i] {
            Item::Text {
                marks,
                origin: Some(origin),
                ..
            } if marks.without(drop) != *marks => Some((origin.clone(), drop)),
            _ => None,
        })
        .collect()
}

/// Breaks and blank text at either end of a paragraph mean nothing in
/// markdown (a trailing `\` would even turn literal).
fn trim_breaks(mut items: Vec<Item>) -> Vec<Item> {
    // Only spaces and tabs: markdown keeps other whitespace, such as a
    // non-breaking space, as text.
    let blank = |item: &Item| match item {
        Item::Break => true,
        Item::Text { text, .. } => text.trim_matches([' ', '\t']).is_empty(),
        _ => false,
    };
    while items.last().is_some_and(blank) {
        items.pop();
    }
    let leading = items.iter().take_while(|item| blank(item)).count();
    items.drain(..leading);
    items
}
