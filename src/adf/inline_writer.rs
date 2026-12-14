//! Writes flattened inline [`Item`]s as markdown, in one delimiter
//! [`Style`], recording where each text and delimiter run went so
//! [`super::reparse`] can check the result.
//!
//! Items are grouped into runs that share a link (a link is the outermost
//! span, as `[...](...)`), and each run is written with a stack of open
//! strong/em/strike delimiters. Code spans and non-text nodes are
//! "transparent": they sit inside whatever delimiters the next text needs,
//! so a bold `a`, code `x`, bold `b` comes back as `**a`x`b**`. Leading and
//! trailing whitespace of marked text is moved outside its delimiters, which
//! markdown requires.

use std::ops::Range;

use super::escape;
use super::inline_items::{Item, Mark, Marks};
use super::inline_md::{Mode, Style};
use super::reparse::Span;

/// Rendered markdown, and the spans [`super::reparse::misread`] checks.
pub(super) struct Written {
    pub(super) out: String,
    pub(super) texts: Vec<Span>,
    pub(super) delimiters: Vec<Span>,
}

/// Writes `items` (indexed as the spans will report them) in `style`.
pub(super) fn write(items: &[Item], mode: Mode, style: Style) -> Written {
    let mut writer = Writer {
        out: String::new(),
        mode,
        style,
        stack: Vec::new(),
        pending: String::new(),
        texts: Vec::new(),
        delimiters: Vec::new(),
        labels: Vec::new(),
        last_text: 0,
    };
    let mut start = 0;
    while start < items.len() {
        let link = items[start].link();
        let len = items[start..]
            .iter()
            .take_while(|item| item.link() == link)
            .count();
        writer.run(&items[start..start + len], start, link);
        start += len;
    }
    writer.flush_pending(true);
    writer
        .out
        .truncate(writer.out.trim_end_matches([' ', '\t']).len());
    writer.escape_labels();
    Written {
        out: writer.out,
        texts: writer.texts,
        delimiters: writer.delimiters,
    }
}

struct Writer {
    out: String,
    mode: Mode,
    style: Style,
    /// Open delimiters, innermost last, with the text that closes each.
    stack: Vec<(Mark, &'static str)>,
    /// Whitespace waiting to be written once we know which side of a
    /// delimiter it belongs on.
    pending: String,
    texts: Vec<Span>,
    delimiters: Vec<Span>,
    /// Where each [`Item::Label`] went, brackets included.
    labels: Vec<Range<usize>>,
    /// The item of the text written last, which owns the delimiters that
    /// close after it.
    last_text: usize,
}

impl Writer {
    /// Writes the items of one link run; `first` is the index of the first.
    fn run(&mut self, items: &[Item], first: usize, link: Option<&str>) {
        self.flush_pending(false);
        let Some(href) = link else {
            self.items(items, first);
            return self.close_to(Marks::default());
        };
        // Plain text equal to the href, even split across nodes, is an
        // autolink: `[url](url)` would come back as a card.
        if plain_text(items).is_some_and(|text| text == href) && escape::autolinkable(href) {
            self.out.push_str(&format!("<{href}>"));
            return;
        }
        self.guard_bang();
        self.out.push('[');
        self.items(items, first);
        self.close_to(Marks::default());
        self.flush_pending(false);
        self.out.push_str("](");
        self.out.push_str(&escape::link_destination(href));
        self.out.push(')');
    }

    fn items(&mut self, items: &[Item], first: usize) {
        for (i, item) in items.iter().enumerate() {
            match item {
                // Blank text closes what it is not marked with, so a plain
                // space between two bold words stays outside the bold.
                Item::Text { text, marks, .. } if text.trim().is_empty() => {
                    self.close_to(*marks);
                    self.pending.push_str(text);
                }
                Item::Text { text, marks, .. } => self.text(text, *marks, first + i),
                _ => {
                    let next = items[i + 1..].iter().find_map(Item::opaque_marks);
                    self.close_to(next.unwrap_or_default());
                    self.transparent(item);
                }
            }
        }
    }

    fn text(&mut self, text: &str, marks: Marks, item: usize) {
        let core = text.trim_matches(char::is_whitespace);
        let lead = text.len() - text.trim_start_matches(char::is_whitespace).len();
        self.pending.push_str(&text[..lead]);
        self.close_to(marks);
        self.flush_pending(false);
        let order = if self.style.strike_first {
            [Mark::Strike, Mark::Strong, Mark::Em]
        } else {
            [Mark::Strong, Mark::Em, Mark::Strike]
        };
        for mark in order {
            if marks.has(mark) && !self.stack.iter().any(|(open, _)| *open == mark) {
                self.open(mark, item);
            }
        }
        let start = self.out.len();
        escape::push_text(&mut self.out, core, self.mode == Mode::Paragraph);
        self.texts.push(Span {
            range: start..self.out.len(),
            marks,
            item,
        });
        self.last_text = item;
        self.pending.push_str(&text[lead + core.len()..]);
    }

    fn transparent(&mut self, item: &Item) {
        match item {
            Item::Break if self.mode == Mode::Heading => self.pending.push(' '),
            Item::Break if self.mode == Mode::Cell => {
                self.flush_pending(false);
                self.out.push_str("<br>");
            }
            Item::Break => {
                self.flush_pending(true);
                self.out.push_str("\\\n");
            }
            Item::Code { text, .. } => {
                self.flush_pending(false);
                let span = escape::code_span(text, self.mode == Mode::Cell);
                self.out.push_str(&span);
            }
            Item::Raw(markdown) => {
                self.flush_pending(false);
                if markdown.starts_with('[') {
                    self.guard_bang();
                }
                self.out.push_str(markdown);
            }
            Item::Label(text) => {
                self.flush_pending(false);
                self.guard_bang();
                let start = self.out.len();
                self.out.push_str(&format!("[{text}]"));
                self.labels.push(start..self.out.len());
            }
            Item::Text { .. } => {}
        }
    }

    /// Escapes the brackets of each label that what follows would make
    /// link syntax: `(` or `[` (an inline or reference link), or `:` at the
    /// start of a paragraph (a link reference definition, which would hide
    /// the whole paragraph). Elsewhere `[DONE]` stays as it reads.
    fn escape_labels(&mut self) {
        for label in std::mem::take(&mut self.labels).into_iter().rev() {
            let next = self.out[label.end..].chars().next();
            let defines = next == Some(':') && label.start == 0 && self.mode == Mode::Paragraph;
            if matches!(next, Some('(' | '[')) || defines {
                self.insert_backslash(label.end - 1);
                self.insert_backslash(label.start);
            }
        }
    }

    /// Escapes a `!` just written, which right before `[` would make a link
    /// an image.
    fn guard_bang(&mut self) {
        if !self.out.ends_with('!') {
            return;
        }
        self.insert_backslash(self.out.len() - 1);
    }

    /// Escapes the character at `at`, keeping the recorded spans on the
    /// text they were recorded for.
    fn insert_backslash(&mut self, at: usize) {
        self.out.insert(at, '\\');
        for span in self.texts.iter_mut().chain(&mut self.delimiters) {
            span.range = shift(&span.range, at);
        }
    }

    /// Opens `mark` for the text of `item`. `*` is preferred; right after
    /// another `*` (an adjacent close or open), `_` is used instead, unless
    /// the style says otherwise, so the runs cannot merge into one ambiguous
    /// delimiter run like `***`.
    fn open(&mut self, mark: Mark, item: usize) {
        let underscore = !self.style.star && self.out.ends_with('*');
        let (open, close) = match mark {
            Mark::Strong if underscore => ("__", "__"),
            Mark::Strong => ("**", "**"),
            Mark::Em if underscore => ("_", "_"),
            Mark::Em => ("*", "*"),
            Mark::Strike => ("~~", "~~"),
        };
        self.delimiter(open, mark, item);
        self.stack.push((mark, close));
    }

    /// Closes open delimiters down to the longest prefix that `keep` still
    /// wants.
    fn close_to(&mut self, keep: Marks) {
        let kept = self
            .stack
            .iter()
            .take_while(|(mark, _)| keep.has(*mark))
            .count();
        while self.stack.len() > kept {
            if let Some((mark, close)) = self.stack.pop() {
                self.delimiter(close, mark, self.last_text);
            }
        }
    }

    fn delimiter(&mut self, run: &str, mark: Mark, item: usize) {
        let start = self.out.len();
        self.out.push_str(run);
        let mut marks = Marks::default();
        marks.set(mark);
        self.delimiters.push(Span {
            range: start..self.out.len(),
            marks,
            item,
        });
    }

    /// Writes pending whitespace, minus spaces and tabs a markdown parser
    /// would drop at the start of a line or (with `line_end`) at its end.
    fn flush_pending(&mut self, line_end: bool) {
        let mut pending = std::mem::take(&mut self.pending);
        if self.out.is_empty() || self.out.ends_with('\n') {
            pending = pending.trim_start_matches([' ', '\t']).to_string();
        }
        if line_end {
            pending = pending.trim_end_matches([' ', '\t']).to_string();
        }
        self.out.push_str(&pending);
    }
}

/// `range` after a byte is inserted at `at`.
fn shift(range: &Range<usize>, at: usize) -> Range<usize> {
    let moved = |i: usize| if i > at { i + 1 } else { i };
    moved(range.start)..moved(range.end)
}

/// The joined text of `items` when every one is unmarked text.
fn plain_text(items: &[Item]) -> Option<String> {
    items
        .iter()
        .map(|item| match item {
            Item::Text { text, marks, .. } if *marks == Marks::default() => Some(text.as_str()),
            _ => None,
        })
        .collect()
}
