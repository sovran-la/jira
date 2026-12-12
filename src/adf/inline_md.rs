//! ADF inline content → markdown.
//!
//! Inline nodes are first flattened into [`Item`]s, then grouped into runs
//! that share a link (a link is the outermost span, as `[...](...)`), and
//! each run is written with a stack of open strong/em/strike delimiters.
//! Code spans and non-text nodes are "transparent": they sit inside whatever
//! delimiters the next text needs, so a bold `a`, code `x`, bold `b` comes
//! back as `**a`x`b**`. Leading and trailing whitespace of marked text is
//! moved outside its delimiters, which markdown requires.

use serde_json::Value;

use super::escape;
use super::inline_items::{Item, Marks, flatten};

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

/// Renders inline ADF nodes as markdown. Never fails; unknown nodes render
/// their text or content.
pub(super) fn render(nodes: &[Value], mode: Mode) -> String {
    let mut items = Vec::new();
    flatten(nodes, &mut items, 0);
    let items = trim_breaks(items);
    let mut writer = Writer {
        out: String::new(),
        mode,
        stack: Vec::new(),
        pending: String::new(),
    };
    let mut start = 0;
    while start < items.len() {
        let link = items[start].link();
        let len = items[start..]
            .iter()
            .take_while(|item| item.link() == link)
            .count();
        writer.run(&items[start..start + len], link);
        start += len;
    }
    writer.flush_pending(true);
    writer
        .out
        .truncate(writer.out.trim_end_matches([' ', '\t']).len());
    writer.out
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

struct Writer {
    out: String,
    mode: Mode,
    /// Open delimiters, innermost last, with the text that closes each.
    stack: Vec<(Mark, &'static str)>,
    /// Whitespace waiting to be written once we know which side of a
    /// delimiter it belongs on.
    pending: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Strong,
    Em,
    Strike,
}

impl Writer {
    fn run(&mut self, items: &[Item], link: Option<&str>) {
        self.flush_pending(false);
        let Some(href) = link else {
            self.items(items);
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
        self.items(items);
        self.close_to(Marks::default());
        self.flush_pending(false);
        self.out.push_str("](");
        self.out.push_str(&escape::link_destination(href));
        self.out.push(')');
    }

    fn items(&mut self, items: &[Item]) {
        for (i, item) in items.iter().enumerate() {
            match item {
                // Blank text closes what it is not marked with, so a plain
                // space between two bold words stays outside the bold.
                Item::Text { text, marks, .. } if text.trim().is_empty() => {
                    self.close_to(*marks);
                    self.pending.push_str(text);
                }
                Item::Text { text, marks, .. } => self.text(text, *marks),
                _ => {
                    let next = items[i + 1..].iter().find_map(Item::opaque_marks);
                    self.close_to(next.unwrap_or_default());
                    self.transparent(item);
                }
            }
        }
    }

    fn text(&mut self, text: &str, marks: Marks) {
        let core = text.trim_matches(char::is_whitespace);
        let lead = text.len() - text.trim_start_matches(char::is_whitespace).len();
        self.pending.push_str(&text[..lead]);
        self.close_to(marks);
        self.flush_pending(false);
        for (mark, on) in [
            (Mark::Strong, marks.strong),
            (Mark::Em, marks.em),
            (Mark::Strike, marks.strike),
        ] {
            if on && !self.stack.iter().any(|(open, _)| *open == mark) {
                self.open(mark);
            }
        }
        escape::push_text(&mut self.out, core, self.mode == Mode::Paragraph);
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
            Item::Text { .. } => {}
        }
    }

    /// Escapes a `!` just written, which right before `[` would make a link
    /// an image.
    fn guard_bang(&mut self) {
        if self.out.ends_with('!') {
            self.out.insert(self.out.len() - 1, '\\');
        }
    }

    /// Opens `mark`. `*` is preferred; right after another `*` (an adjacent
    /// close or open), `_` is used instead so the runs cannot merge into one
    /// ambiguous delimiter run like `***`.
    fn open(&mut self, mark: Mark) {
        let after_star = self.out.ends_with('*');
        let (open, close) = match mark {
            Mark::Strong if after_star => ("__", "__"),
            Mark::Strong => ("**", "**"),
            Mark::Em if after_star => ("_", "_"),
            Mark::Em => ("*", "*"),
            Mark::Strike => ("~~", "~~"),
        };
        self.out.push_str(open);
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
            if let Some((_, close)) = self.stack.pop() {
                self.out.push_str(close);
            }
        }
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

impl Marks {
    fn has(self, mark: Mark) -> bool {
        match mark {
            Mark::Strong => self.strong,
            Mark::Em => self.em,
            Mark::Strike => self.strike,
        }
    }
}
