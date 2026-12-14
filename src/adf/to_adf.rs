//! Markdown → ADF. Walks `pulldown-cmark` events with a stack of open block
//! frames and a stack of open inline marks; each inline container's children
//! are tidied by [`super::inline_adf`] when it closes.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use serde_json::{Value, json};

use super::frames::{Frame, Kind, frame};
use super::inline_adf::{self, Mark, pop_mark};
use super::links::{self, CardLink};
use super::smart_links::Site;

/// Nesting cap for block quotes and lists. Deeper containers become
/// [`Kind::Passthrough`], flattened into their nearest kept ancestor, so
/// absurd input cannot build a document too deep to serialise or render.
const MAX_DEPTH: usize = 24;

pub(super) fn convert(markdown: &str, site: Option<&Site>) -> Value {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut builder = Builder::new(site);
    for event in Parser::new_ext(markdown, options) {
        builder.event(event);
    }
    builder.finish()
}

struct Image {
    url: String,
    alt: String,
}

struct Builder<'s> {
    site: Option<&'s Site>,
    frames: Vec<Frame>,
    marks: Vec<Mark>,
    image: Option<Image>,
    link: CardLink,
}

impl<'s> Builder<'s> {
    fn new(site: Option<&'s Site>) -> Self {
        Builder {
            site,
            frames: vec![frame(Kind::Doc)],
            marks: Vec::new(),
            image: None,
            link: CardLink::default(),
        }
    }

    fn event(&mut self, event: Event<'_>) {
        self.link.observe(&event, self.site);
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text),
            Event::Code(code) => self.inline(inline_adf::text(&code, &self.marks, true)),
            Event::Html(html) => match self.raw_frame() {
                Some(frame) => frame.text.push_str(&html),
                None => self.inline(inline_adf::text(&html, &self.marks, false)),
            },
            Event::InlineHtml(html) if is_br(&html) => self.hard_break(),
            Event::InlineHtml(html) | Event::InlineMath(html) | Event::DisplayMath(html) => {
                self.inline(inline_adf::text(&html, &self.marks, false))
            }
            Event::FootnoteReference(name) => {
                self.inline(inline_adf::text(&format!("[^{name}]"), &self.marks, false))
            }
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => self.hard_break(),
            Event::Rule => {
                self.close_implicit();
                self.push_child(json!({"type": "rule"}));
            }
            Event::TaskListMarker(done) => self.text(if done { "[x] " } else { "[ ] " }),
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        let kind = match tag {
            Tag::Paragraph => Kind::Paragraph,
            Tag::Heading { level, .. } => Kind::Heading(level as u8),
            Tag::BlockQuote(_) => self.container(Kind::BlockQuote),
            Tag::CodeBlock(kind) => Kind::CodeBlock(match kind {
                CodeBlockKind::Fenced(info) => info
                    .split_whitespace()
                    .next()
                    .filter(|lang| !lang.is_empty())
                    .map(str::to_string),
                CodeBlockKind::Indented => None,
            }),
            Tag::HtmlBlock => Kind::HtmlBlock,
            Tag::List(Some(start)) => self.container(Kind::OrderedList(start)),
            Tag::List(None) => self.container(Kind::BulletList),
            Tag::Item if self.top_kind() == &Kind::Passthrough => Kind::Passthrough,
            Tag::Item => Kind::Item,
            Tag::Table(_) => Kind::Table,
            Tag::TableHead | Tag::TableRow => Kind::Row,
            Tag::TableCell => Kind::Cell {
                header: self.in_table_head(),
            },
            Tag::Emphasis => return self.marks.push(Mark::Em),
            Tag::Strong => return self.marks.push(Mark::Strong),
            Tag::Strikethrough => return self.marks.push(Mark::Strike),
            Tag::Link {
                link_type,
                dest_url,
                ..
            } => {
                return self
                    .marks
                    .push(Mark::Link(links::href(link_type, &dest_url)));
            }
            Tag::Image { dest_url, .. } => {
                self.image = Some(Image {
                    url: dest_url.to_string(),
                    alt: String::new(),
                });
                return;
            }
            // Not enabled in the parser options; nothing to build.
            Tag::FootnoteDefinition(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::Superscript
            | Tag::Subscript
            | Tag::MetadataBlock(_) => return,
        };
        self.close_implicit();
        self.frames.push(frame(kind));
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Emphasis => pop_mark(&mut self.marks, |m| *m == Mark::Em),
            TagEnd::Strong => pop_mark(&mut self.marks, |m| *m == Mark::Strong),
            TagEnd::Strikethrough => pop_mark(&mut self.marks, |m| *m == Mark::Strike),
            TagEnd::Link => {
                pop_mark(&mut self.marks, |m| matches!(m, Mark::Link(_)));
                // A link in an image's alt text made no nodes of its own.
                if let Some(link) = self.link.take().filter(|_| self.image.is_none()) {
                    link.replace(&mut self.top().children);
                }
            }
            TagEnd::Image => self.finish_image(),
            TagEnd::FootnoteDefinition
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::MetadataBlock(_) => {}
            _ => {
                self.close_implicit();
                self.close_frame();
            }
        }
    }

    fn text(&mut self, text: &str) {
        if let Some(image) = &mut self.image {
            image.alt.push_str(text);
        } else if let Some(frame) = self.raw_frame() {
            frame.text.push_str(text);
        } else {
            self.inline(inline_adf::text(text, &self.marks, false));
        }
    }

    fn hard_break(&mut self) {
        if matches!(self.top_kind(), Kind::Heading(_)) {
            // A heading renders on one line, so a break in one is a space.
            self.text(" ");
        } else {
            self.inline(Some(json!({"type": "hardBreak"})));
        }
    }

    /// Images are out of scope (attachments need uploads), so one becomes its
    /// alt text linked to its URL.
    fn finish_image(&mut self) {
        let Some(image) = self.image.take() else {
            return;
        };
        let label = if image.alt.is_empty() {
            &image.url
        } else {
            &image.alt
        };
        let mut marks = self.marks.clone();
        if !marks.iter().any(|m| matches!(m, Mark::Link(_))) {
            marks.push(Mark::Link(image.url.clone()));
        }
        self.inline(inline_adf::text(label, &marks, false));
    }

    fn inline(&mut self, node: Option<Value>) {
        let Some(node) = node else { return };
        if !matches!(
            self.top_kind(),
            Kind::Paragraph | Kind::ImplicitParagraph | Kind::Heading(_) | Kind::Cell { .. }
        ) {
            self.frames.push(frame(Kind::ImplicitParagraph));
        }
        let index = self.top().children.len();
        self.link.pushing(index);
        self.top().children.push(node);
    }

    /// The frame collecting raw text, if a code or HTML block is open.
    fn raw_frame(&mut self) -> Option<&mut Frame> {
        let frame = self.frames.last_mut()?;
        matches!(frame.kind, Kind::CodeBlock(_) | Kind::HtmlBlock).then_some(frame)
    }

    fn container(&self, kind: Kind) -> Kind {
        let depth = self
            .frames
            .iter()
            .filter(|f| {
                matches!(
                    f.kind,
                    Kind::BlockQuote | Kind::BulletList | Kind::OrderedList(_)
                )
            })
            .count();
        if depth >= MAX_DEPTH {
            Kind::Passthrough
        } else {
            kind
        }
    }

    /// pulldown-cmark's `TableHead` is mapped to a row, and it is always the
    /// table's first: a cell is a header while the table has no rows yet.
    fn in_table_head(&self) -> bool {
        self.frames
            .iter()
            .rev()
            .find(|f| f.kind == Kind::Table)
            .is_some_and(|table| table.children.is_empty())
    }

    fn close_implicit(&mut self) {
        if self.top_kind() == &Kind::ImplicitParagraph {
            self.close_frame();
        }
    }

    fn close_frame(&mut self) {
        if self.frames.len() <= 1 {
            return; // never pop the document
        }
        let Some(frame) = self.frames.pop() else {
            return;
        };
        for node in frame.build(self.site) {
            self.push_child(node);
        }
    }

    fn push_child(&mut self, node: Value) {
        if let Some(frame) = self
            .frames
            .iter_mut()
            .rev()
            .find(|f| f.kind != Kind::Passthrough)
        {
            frame.children.push(node);
        }
    }

    fn top(&mut self) -> &mut Frame {
        let index = self
            .frames
            .iter()
            .rposition(|f| f.kind != Kind::Passthrough)
            .unwrap_or(0);
        &mut self.frames[index]
    }

    fn top_kind(&self) -> &Kind {
        self.frames.last().map_or(&Kind::Doc, |f| &f.kind)
    }

    fn finish(mut self) -> Value {
        while self.frames.len() > 1 {
            self.close_frame();
        }
        let content = self.frames.pop().map(|f| f.children).unwrap_or_default();
        json!({"type": "doc", "version": 1, "content": content})
    }
}

fn is_br(html: &str) -> bool {
    let tag: String = html.chars().filter(|c| !c.is_whitespace()).collect();
    matches!(tag.to_ascii_lowercase().as_str(), "<br>" | "<br/>")
}
