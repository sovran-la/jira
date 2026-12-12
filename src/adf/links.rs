//! Markdown links on the way to ADF: the href a link mark carries, and the
//! one link shape that becomes a smart link instead.
//!
//! `[url](url)`, an inline link whose whole content is plain text equal to
//! its destination, where the destination is a browse URL on the site,
//! becomes an `inlineCard`, exactly as the bare URL would. ADF → markdown
//! writes a card that way when a bare key or URL would run into the text
//! beside it. A link mark never renders like that (its text equal to an
//! autolinkable href renders as `<url>`), so no link turns into a card.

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
    /// Text nodes the builder made for the link's content.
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
                        nodes: 0,
                    });
            }
            Event::Text(text) => {
                if let Some(open) = &mut self.open {
                    open.text.push_str(text);
                    open.nodes += usize::from(!text.is_empty());
                }
            }
            // Ended by the builder through `take`.
            Event::End(TagEnd::Link) => {}
            // Anything else in the link (marks, code, breaks, an image) is
            // formatting the author chose: the link stays a link.
            _ => self.open = None,
        }
    }

    /// The link that just ended, if it was a candidate.
    pub(super) fn take(&mut self) -> Option<Candidate> {
        self.open.take()
    }
}

impl Candidate {
    /// Replaces the link's text nodes, the last ones in `children`, with a
    /// card when the text is exactly the destination.
    pub(super) fn replace(self, children: &mut Vec<Value>) {
        if self.text != self.dest || self.nodes == 0 || self.nodes > children.len() {
            return;
        }
        children.truncate(children.len() - self.nodes);
        children.push(json!({"type": "inlineCard", "attrs": {"url": self.card}}));
    }
}
