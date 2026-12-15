//! An `inlineCard` → markdown, in the plainest form that markdown → ADF reads
//! back as the same card next to its neighbouring nodes:
//!
//! 1. the bare key, for a browse URL with nothing after the key, where
//!    [`smart_links::split`] would read the key on its own;
//! 2. the bare URL, where it would read the whole URL as one token (never
//!    for a URL ending in punctuation such as `)` or `.`, which a bare URL
//!    leaves out);
//! 3. otherwise `[url](url)` for a browse URL (on any host: ADF does not say
//!    which site it came from), which [`super::links`] turns back into a
//!    card; `<url>` for any other autolinkable URL, else `[url](url)`, which
//!    keep at least the link.
//!
//! Neither bare form follows marked text ending in punctuation whose
//! delimiters close before the card (`**x.**[url](url)`): a delimiter
//! there cannot close before a word character.
//!
//! Neighbours are judged as markdown → ADF will see them. A node that is not
//! text or a break (a mention, date, another card) renders as text whose
//! edges are not inspected, and counts as a word character: that only ever
//! picks a more explicit form.

use serde_json::Value;

use super::{escape, node_type, smart_links};

/// Stands in for a neighbour whose rendered text is not inspected.
const OPAQUE: char = 'x';

pub(super) fn card(url: &str, nodes: &[Value], i: usize) -> String {
    let prev = i.checked_sub(1).and_then(|p| nodes.get(p));
    let before = edge(prev, |t| t.chars().next_back());
    // Text ending inside a URL would swallow a bare key or URL after it,
    // and a delimiter closing after punctuation cannot close before a word
    // character, so neither bare form can follow those.
    let clear = !ends_in_url(nodes, i) && !closes_after_punctuation(nodes, i);
    if let Some(key) = smart_links::browse_key(url) {
        let next = edge(nodes.get(i + 1), |t| t.chars().next());
        let lost = following(nodes, i, key) == After::Lost;
        if clear && !lost && smart_links::key_stands_alone(before, next) {
            return key.to_string();
        }
    }
    let url_alone = match following(nodes, i, url) {
        After::Separate => smart_links::url_token(url) == url,
        After::Joins(text) => smart_links::url_token(&format!("{url}{text}")) == url,
        After::Lost => false,
    };
    if clear && before.is_none_or(|c| !c.is_alphanumeric()) && url_alone {
        escape::text(url)
    } else if smart_links::is_browse_url(url) || !escape::autolinkable(url) {
        explicit(url)
    } else {
        format!("<{url}>")
    }
}

/// `[url](url)`. `|` and `&` are escaped in the destination too, so a table
/// cell or an entity name cannot change it.
fn explicit(url: &str) -> String {
    let destination = escape::link_destination(url)
        .replace('|', "\\|")
        .replace('&', "\\&");
    format!("[{}]({destination})", escape::text(url))
}

/// What markdown → ADF finds right after a card's text.
#[derive(Debug, PartialEq, Eq)]
enum After {
    /// A boundary: the paragraph end, a break, code, a link, or a
    /// delimiter that starts new formatting.
    Separate,
    /// Text that continues the card's own text node.
    Joins(String),
    /// A delimiter that could not open right after the card's text, so the
    /// following text would lose its formatting.
    Lost,
}

/// What follows the card at `nodes[i]` when it renders as `written`.
fn following(nodes: &[Value], i: usize, written: &str) -> After {
    let Some(next) = nodes.get(i + 1) else {
        return After::Separate;
    };
    match node_type(next) {
        "hardBreak" => return After::Separate,
        "text" => {}
        _ => return After::Joins(OPAQUE.to_string()),
    }
    if has_mark(next, "code") || has_mark(next, "link") {
        return After::Separate;
    }
    let text = text_of(next);
    let Some(first) = text.chars().next() else {
        return After::Joins(OPAQUE.to_string());
    };
    let opens = delimiters(next);
    if !opens.is_empty() && !first.is_whitespace() {
        // A left-flanking run: before punctuation, only after punctuation.
        let last = written.chars().next_back().unwrap_or(' ');
        if !first.is_alphanumeric() && last.is_alphanumeric() {
            return After::Lost;
        }
        let shared = i
            .checked_sub(1)
            .map_or(Some(Vec::new()), |p| open_before(&nodes[p]));
        if shared.is_some_and(|shared| opens.iter().any(|m| !shared.contains(m))) {
            return After::Separate;
        }
    }
    let mut joined = text.to_string();
    let mut j = i + 2;
    while let Some(node) = nodes.get(j) {
        match node_type(node) {
            "text" if node.get("marks") == next.get("marks") => joined.push_str(text_of(node)),
            "text" | "hardBreak" => break,
            _ => {
                joined.push(OPAQUE);
                break;
            }
        }
        j += 1;
    }
    After::Joins(joined)
}

/// The delimiter marks open when the writer reaches a card after `prev`, or
/// `None` when that depends on nodes further back.
fn open_before(prev: &Value) -> Option<Vec<&str>> {
    match node_type(prev) {
        // A link run closes its delimiters when it ends.
        "text" if has_mark(prev, "link") => Some(Vec::new()),
        "text" if !has_mark(prev, "code") => Some(delimiters(prev)),
        _ => None,
    }
}

/// Whether the writer closes a delimiter right before the card at
/// `nodes[i]`, after punctuation: the text before it has marks the text
/// after it does not keep open, and ends in punctuation.
fn closes_after_punctuation(nodes: &[Value], i: usize) -> bool {
    let Some(prev) = i.checked_sub(1).map(|p| &nodes[p]) else {
        return false;
    };
    let Some(open) = open_before(prev) else {
        return false;
    };
    let kept = nodes.get(i + 1).and_then(open_before).unwrap_or_default();
    let last = text_of(prev).chars().next_back();
    open.iter().any(|m| !kept.contains(m))
        && last.is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace())
}

/// Whether the text run before `nodes[i]` ends inside an http(s) URL.
fn ends_in_url(nodes: &[Value], i: usize) -> bool {
    let Some(prev) = i.checked_sub(1).map(|p| &nodes[p]) else {
        return false;
    };
    let mut run = String::new();
    for node in nodes[..i].iter().rev() {
        if node_type(node) != "text" || node.get("marks") != prev.get("marks") {
            break;
        }
        run.insert_str(0, text_of(node));
    }
    let tail = run
        .rsplit(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    tail.contains("http://") || tail.contains("https://")
}

/// The first or last character of a neighbour, as markdown → ADF sees it.
fn edge(node: Option<&Value>, pick: impl Fn(&str) -> Option<char>) -> Option<char> {
    match node_type(node?) {
        "hardBreak" => None,
        "text" => Some(pick(text_of(node?)).unwrap_or(OPAQUE)),
        _ => Some(OPAQUE),
    }
}

fn text_of(node: &Value) -> &str {
    node.get("text").and_then(Value::as_str).unwrap_or("")
}

fn marks(node: &Value) -> impl Iterator<Item = &str> {
    node.get("marks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(node_type)
}

fn has_mark(node: &Value, name: &str) -> bool {
    marks(node).any(|m| m == name)
}

/// The strong/em/strike marks of a text node.
fn delimiters(node: &Value) -> Vec<&str> {
    marks(node)
        .filter(|m| matches!(*m, "strong" | "em" | "strike"))
        .collect()
}
