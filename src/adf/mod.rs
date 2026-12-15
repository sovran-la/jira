//! Markdown ↔ Atlassian Document Format. Markdown → ADF for everything written
//! (via `pulldown-cmark`), ADF → markdown so `jira_view` reads cleanly, and
//! bare issue keys of the configured projects and browse URLs turned into
//! smart links.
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
//!   the site (autolinks included): the author chose that text. Bare keys
//!   and bare browse URLs in text become `inlineCard`s, and so does one
//!   link shape: an inline link whose whole text is its own destination, a
//!   browse URL on the site, as in `[url](url)`.
//! - Browse URLs on the site are recognised over http or https and any host
//!   case, and are rewritten onto the configured site; query and fragment
//!   are kept. A browse URL on another host stays text.
//! - Smart links are never made inside code, links, or other URLs. An
//!   `inlineCard` cannot carry marks, so `**ENG-1**` loses its bold.
//! - Images (attachments need uploads) become their alt text linked to the
//!   image URL. Raw HTML is kept as literal text; `<br>` is a hard break.
//! - ADF block quotes and list items hold only paragraphs, lists and code
//!   blocks. A heading there becomes a bold paragraph, a nested quote is
//!   unwrapped into its parent, a rule is dropped, and a table becomes one
//!   paragraph per row (cells joined by ` | `, header row bold).
//! - The bracketed stand-ins for status lozenges, attachments and dates
//!   (`[DONE]`, `[attachment: x.png]`) are escaped (`\[DONE\]`) where what
//!   follows would make them a link: `(` or `[` right after, or `:` when
//!   one starts a paragraph (a link reference definition).
//! - A card renders in the plainest form that re-parses as the same card
//!   next to its neighbours: the bare key when its URL is exactly
//!   `http(s)://<any host>/browse/KEY` and the key stands alone (`ENG-7.`),
//!   else the bare URL (`url**x**`), else, when a word character or other
//!   text would run into it or the URL ends in punctuation a bare URL
//!   leaves out (`)`, `.`), `[url](url)` for a browse URL on any host,
//!   `<url>` for any other autolinkable URL, else `[url](url)`
//!   (`[url](url)x`).
//!
//! Round trips: every construct in the round-trip corpus and the fixtures
//! (`tests/round_trip.rs`, `tests/fixtures.rs`) normalises once through
//! [`markdown_to_adf`] then [`adf_to_markdown`], and is a fixed point after
//! that.
//! - Emphasis is written only in forms that re-parse as the same marks
//!   (checked by parsing the rendered text). A mark that would not re-parse
//!   is dropped rather than written as literal `*` or `_`: bold punctuation
//!   right after a word character (plain `a`, bold `.`) or bold text ending
//!   in punctuation before one, and strike closing together with bold or
//!   italic right before a word character, where the strike is kept. Which
//!   marks to drop is chosen greedily, so some paragraphs lose more marks
//!   than strictly necessary. No rendering has stray delimiters, and every
//!   mark that survives comes back.
//! - Whitespace-only text inside delimiters (a heading's break, a space
//!   marked on its own) is moved out of its marks by markdown → ADF, so
//!   such markdown settles on the second round. Seeded random markdown
//!   documents are checked for valid ADF only.

mod card_md;
mod escape;
mod frames;
mod from_adf;
mod inline_adf;
mod inline_items;
mod inline_md;
mod inline_writer;
mod links;
mod lists_md;
mod nesting;
mod reparse;
mod smart_links;
mod table_md;
mod to_adf;

#[cfg(test)]
mod tests;

use pulldown_cmark::Options;
use serde_json::Value;

/// The markdown extensions markdown → ADF parses with, which the renderer's
/// re-parse check must match.
const MARKDOWN_OPTIONS: Options = Options::ENABLE_TABLES.union(Options::ENABLE_STRIKETHROUGH);

/// Converts markdown to an ADF document, `{"type": "doc", "version": 1,
/// "content": [...]}`. `site` is the configured Jira base URL, e.g.
/// `https://acme.atlassian.net`. Bare issue keys whose project is one of
/// `project_keys` (compared ignoring ASCII case) link to
/// `<site>/browse/KEY`; other key-shaped text such as `UTF-8` stays text.
/// Browse URLs on the site become smart links whatever their project. With
/// an empty or unusable `site`, no smart links are made.
///
/// ```
/// let projects = vec!["ENG".to_string()];
/// let doc = sovran_jira::adf::markdown_to_adf("ENG-1 is UTF-8", "https://acme.atlassian.net", &projects);
/// assert_eq!(doc["content"][0]["content"][0]["type"], "inlineCard");
/// assert_eq!(doc["content"][0]["content"][1]["text"], " is UTF-8");
/// ```
///
/// Never panics; any input yields a valid document (empty markdown gives an
/// empty `content`).
pub fn markdown_to_adf(markdown: &str, site: &str, project_keys: &[String]) -> Value {
    let site = smart_links::Site::parse(site).map(|site| site.with_projects(project_keys));
    to_adf::convert(markdown, site.as_ref())
}

/// Renders an ADF document as markdown. Also accepts a bare node or an array
/// of nodes. Never panics: malformed nodes, unknown types and missing
/// attributes render whatever text they have, and anything else is skipped.
/// The result has no trailing newline; an empty document gives `""`.
pub fn adf_to_markdown(doc: &Value) -> String {
    from_adf::render(doc)
}

/// A node's `type`, or `""`.
fn node_type(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

/// A node's `content` array, or nothing when it is missing or not an array.
fn children(node: &Value) -> &[Value] {
    node.get("content")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// A string attribute.
fn attr_str<'a>(node: &'a Value, key: &str) -> Option<&'a str> {
    node.get("attrs")?.get(key)?.as_str()
}
