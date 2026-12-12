//! Markdown ↔ Atlassian Document Format. Markdown → ADF for everything written
//! (via `pulldown-cmark`), ADF → markdown so `jira_view` reads cleanly, and
//! bare issue keys and browse URLs turned into smart links.
//!
//! Supported both ways: paragraphs, headings 1-6, hard breaks; bold, italic,
//! strikethrough, inline code, links; bullet and ordered lists, nested;
//! fenced code with a language; block quotes; rules; GFM tables; and smart
//! links (`inlineCard`). ADF → markdown also renders what markdown has no
//! syntax for (mentions, media, emoji, status, dates, panels, expands, task
//! and decision lists, cards) as readable text instead of dropping it.
//!
//! Choices where markdown and ADF do not line up:
//! - A markdown link keeps its link mark even when its URL is a browse URL on
//!   the site (autolinks included): the author chose that text. Only bare
//!   keys and bare browse URLs in text become `inlineCard`s.
//! - Browse URLs on the site are recognised over http or https and any host
//!   case, and are rewritten onto the configured site; query and fragment
//!   are kept. A browse URL on another host stays text.
//! - Smart links are never made inside code, links, or other URLs. An
//!   `inlineCard` cannot carry marks, so `**ENG-1**` loses its bold.
//! - Images (attachments need uploads) become their alt text linked to the
//!   image URL. Raw HTML is kept as literal text; `<br>` is a hard break.
//! - A card whose URL is exactly `https://<any host>/browse/KEY` renders as
//!   the bare key; any other card renders as its URL.
//!
//! [`markdown_to_adf`] then [`adf_to_markdown`] normalises markdown once;
//! after that the pair is a fixed point.

mod frames;
mod inline_adf;
mod smart_links;
mod to_adf;

#[cfg(test)]
mod tests;

use serde_json::Value;

/// Converts markdown to an ADF document, `{"type": "doc", "version": 1,
/// "content": [...]}`. `site` is the configured Jira base URL, e.g.
/// `https://acme.atlassian.net`; bare issue keys link to `<site>/browse/KEY`.
/// With an empty or unusable `site`, no smart links are made.
///
/// Never panics; any input yields a valid document (empty markdown gives an
/// empty `content`).
pub fn markdown_to_adf(markdown: &str, site: &str) -> Value {
    let site = smart_links::Site::parse(site);
    to_adf::convert(markdown, site.as_ref())
}
