//! Markdown links on the way to ADF: the href a link mark carries, and the
//! one link shape that becomes a smart link instead.
//!
//! `[url](url)`, an inline link whose whole content is plain text equal to
//! its destination, where the destination is a browse URL on the site,
//! becomes an `inlineCard`, exactly as the bare URL would. ADF → markdown
//! writes a card that way when a bare key or URL would run into the text
//! beside it. A link mark never renders like that: when its text, joined
//! across nodes and with no strong/em/strike/code, equals an autolinkable
//! href it renders as `<url>`, so no link turns into a card.

use pulldown_cmark::{CowStr, Event, LinkType, Tag, TagEnd};
use serde_json::{Value, json};

use super::escape;
use super::smart_links::Site;

/// The href for a link mark. pulldown-cmark gives `<a@b.com>` a bare
/// address as its URL.
pub(super) fn href(link_type: LinkType, dest_url: &CowStr<'_>) -> String {
    if link_type == LinkType::Email && !dest_url.starts_with("mailto:") {
        format!("mailto:{dest_url}")
    } else {
        dest_url.to_string()
    }
}

/// Watches markdown events for an open link that may still turn out to be
/// a card.
#[derive(Debug, Default)]
pub(super) struct CardLink {
    open: Option<Candidate>,
}

/// An inline link to a browse URL on the site, with only text seen in it so
/// far.
#[derive(Debug)]
pub(super) struct Candidate {
    dest: String,
    /// The card's URL, canonical on the configured site.
    card: String,
    text: String,
    /// Where the builder put the link's first node in its container.
    start: Option<usize>,
    /// Nodes the builder made for the link's content.
    nodes: usize,
}

impl CardLink {
    /// Looks at `event` before the builder handles it.
    pub(super) fn observe(&mut self, event: &Event<'_>, site: Option<&Site>) {
        match event {
            Event::Start(Tag::Link {
                link_type: LinkType::Inline,
                dest_url,
                ..
            }) => {
                self.open = site
                    .filter(|_| escape::autolinkable(dest_url))
                    .and_then(|site| site.canonical_browse_url(dest_url))
                    .map(|card| Candidate {
                        dest: dest_url.to_string(),
                        card,
                        text: String::new(),
                        start: None,
                        nodes: 0,
                    });
            }
            Event::Text(text) => {
                if let Some(open) = &mut self.open {
                    open.text.push_str(text);
                }
            }
            // Ended by the builder through `take`.
            Event::End(TagEnd::Link) => {}
            // Anything else in the link (marks, code, breaks, an image) is
            // formatting the author chose: the link stays a link.
            _ => self.open = None,
        }
    }

    /// The builder is about to push an inline node at `index` of its
    /// current container. Text that goes elsewhere (an image's alt text)
    /// never gets here.
    pub(super) fn pushing(&mut self, index: usize) {
        if let Some(open) = &mut self.open {
            open.start.get_or_insert(index);
            open.nodes += 1;
        }
    }

    /// The link that just ended, if it was a candidate.
    pub(super) fn take(&mut self) -> Option<Candidate> {
        self.open.take()
    }
}

impl Candidate {
    /// Replaces the link's nodes with a card when its text is exactly the
    /// destination, and only when they are exactly the last nodes of
    /// `children`: anything else in between means they went elsewhere.
    pub(super) fn replace(self, children: &mut Vec<Value>) {
        let Some(start) = self.start else { return };
        if self.text != self.dest || children.len().checked_sub(start) != Some(self.nodes) {
            return;
        }
        children.truncate(start);
        children.push(json!({"type": "inlineCard", "attrs": {"url": self.card}}));
    }
}
