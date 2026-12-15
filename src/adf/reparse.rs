//! Checks rendered inline markdown against the marks it was written for, by
//! parsing it the way markdown → ADF does.
//!
//! Whether a `*`, `_` or `~` run opens or closes emphasis depends on the
//! characters on both sides of it, on the runs around it, and on CommonMark's
//! rule of three. Rather than mirror those rules, [`super::inline_md`] writes
//! a candidate and asks the parser itself which text came back with which
//! marks.

use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};

use super::inline_items::{Mark, Marks};

/// Part of the rendered markdown and the item it was written for: either
/// that item's escaped text with the marks it must come back with, or one
/// delimiter run opened or closed for it, with its one mark.
#[derive(Debug, Clone)]
pub(super) struct Span {
    pub(super) range: Range<usize>,
    pub(super) marks: Marks,
    pub(super) item: usize,
}

/// What did not come back as written, by item.
#[derive(Debug, Default)]
pub(super) struct Misread {
    /// The marks an item's text lost (all of its marks when it only gained
    /// some), and the mark of each delimiter that came back as literal text.
    pub(super) lost: Vec<(usize, Marks)>,
    /// For text that gained a mark it was not written with, the nearest
    /// delimiters of that mark on either side, which paired across it.
    pub(super) paired: Vec<(usize, Marks)>,
}

impl Misread {
    pub(super) fn is_empty(&self) -> bool {
        self.lost.is_empty() && self.paired.is_empty()
    }
}

/// Re-parses `markdown` and reports what did not come back as written;
/// empty when it re-parses exactly as written. `texts` and `delimiters` are
/// each in order and do not overlap.
pub(super) fn misread(markdown: &str, texts: &[Span], delimiters: &[Span]) -> Misread {
    let mut bad = Misread::default();
    let mut marks = Marks::default();
    let mut depth = [0usize; 3];
    for (event, range) in Parser::new_ext(markdown, super::MARKDOWN_OPTIONS).into_offset_iter() {
        let (slot, open) = match event {
            Event::Start(Tag::Strong) => (0, true),
            Event::End(TagEnd::Strong) => (0, false),
            Event::Start(Tag::Emphasis) => (1, true),
            Event::End(TagEnd::Emphasis) => (1, false),
            Event::Start(Tag::Strikethrough) => (2, true),
            Event::End(TagEnd::Strikethrough) => (2, false),
            Event::Text(_) => {
                for span in overlapping(texts, &range).filter(|span| span.marks != marks) {
                    let lost = span.marks.without(marks);
                    let lost = if lost == Marks::default() {
                        span.marks
                    } else {
                        lost
                    };
                    bad.lost.push((span.item, lost));
                    let gained = marks.without(span.marks);
                    bad.paired.extend(paired_across(delimiters, span, gained));
                }
                bad.lost
                    .extend(overlapping(delimiters, &range).map(|span| (span.item, span.marks)));
                continue;
            }
            _ => continue,
        };
        depth[slot] = if open {
            depth[slot] + 1
        } else {
            depth[slot].saturating_sub(1)
        };
        marks = Marks {
            strong: depth[0] > 0,
            em: depth[1] > 0,
            strike: depth[2] > 0,
        };
    }
    bad
}

/// The delimiters that paired across `span` to give it `gained`: for each
/// gained mark, the nearest delimiter of that mark on either side.
fn paired_across(delimiters: &[Span], span: &Span, gained: Marks) -> Vec<(usize, Marks)> {
    let split = delimiters.partition_point(|d| d.range.end <= span.range.start);
    let (before, after) = delimiters.split_at(split);
    let mut blamed = Vec::new();
    for mark in [Mark::Strong, Mark::Em, Mark::Strike] {
        if !gained.has(mark) {
            continue;
        }
        let carries = |d: &&Span| d.marks.has(mark);
        for d in before
            .iter()
            .rev()
            .find(carries)
            .into_iter()
            .chain(after.iter().find(carries))
        {
            blamed.push((d.item, d.marks));
        }
    }
    blamed
}

/// The spans that share at least one byte with `range`.
fn overlapping<'a>(spans: &'a [Span], range: &Range<usize>) -> impl Iterator<Item = &'a Span> {
    let first = spans.partition_point(|span| span.range.end <= range.start);
    spans[first..]
        .iter()
        .take_while(move |span| span.range.start < range.end)
}
