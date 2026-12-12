//! Flattening ADF inline nodes into [`Item`]s for [`super::inline_md`],
//! including the readable stand-ins for nodes markdown has no syntax for
//! (mentions, emoji, dates, status lozenges, media, smart links).

use serde_json::Value;

use super::{attr_str, children, escape, node_type, smart_links};

/// Past this depth, inline nesting (which ADF never has legitimately) is not
/// followed, so hostile input cannot exhaust the stack.
const MAX_DEPTH: usize = 32;

/// The delimiter marks a text node carries. Underline, colour, sub/sup and
/// the like have no markdown form and render as plain text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Marks {
    pub(super) strong: bool,
    pub(super) em: bool,
    pub(super) strike: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Item {
    Text {
        text: String,
        marks: Marks,
        link: Option<String>,
    },
    Code {
        text: String,
        link: Option<String>,
    },
    /// Markdown already written and escaped: a mention, emoji, card, ...
    Raw(String),
    Break,
}

impl Item {
    pub(super) fn link(&self) -> Option<&str> {
        match self {
            Item::Text { link, .. } | Item::Code { link, .. } => link.as_deref(),
            Item::Raw(_) | Item::Break => None,
        }
    }

    /// The marks of text, which decides which delimiters stay open across
    /// the transparent items before it.
    pub(super) fn opaque_marks(&self) -> Option<Marks> {
        match self {
            Item::Text { marks, .. } => Some(*marks),
            _ => None,
        }
    }
}

pub(super) fn flatten(nodes: &[Value], items: &mut Vec<Item>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut previous_media = false;
    for (i, node) in nodes.iter().enumerate() {
        let kind = node_type(node);
        let is_media = matches!(kind, "media" | "mediaInline");
        if is_media && previous_media {
            items.push(Item::Raw(" ".to_string()));
        }
        previous_media = is_media;
        match kind {
            "text" => text(node, items),
            "hardBreak" => items.push(Item::Break),
            "mention" => {
                let name = attr_str(node, "text")
                    .or_else(|| attr_str(node, "id"))
                    .unwrap_or("unknown");
                let name = name.strip_prefix('@').unwrap_or(name);
                items.push(Item::Raw(format!("@{}", escape::text(name))));
            }
            "emoji" => {
                if let Some(emoji) = attr_str(node, "text").or_else(|| attr_str(node, "shortName"))
                {
                    items.push(Item::Raw(escape::text(emoji)));
                }
            }
            "inlineCard" => {
                if let Some(url) = card_url(node) {
                    items.push(Item::Raw(card(url, nodes, i)));
                }
            }
            "date" => items.push(Item::Raw(date(node))),
            "status" => {
                let label = attr_str(node, "text").unwrap_or("").to_uppercase();
                items.push(Item::Raw(format!("[{}]", escape::text(&label))));
            }
            "media" | "mediaInline" => items.push(Item::Raw(attachment(node))),
            // Template hint text, not content.
            "placeholder" => {}
            "caption" => {
                items.push(Item::Text {
                    text: " ".to_string(),
                    marks: Marks::default(),
                    link: None,
                });
                flatten(children(node), items, depth + 1);
            }
            _ => match node.get("content").and_then(Value::as_array) {
                Some(content) => flatten(content, items, depth + 1),
                None => text(node, items),
            },
        }
    }
}

/// A text node (or any node with a `text` string), split on newlines.
fn text(node: &Value, items: &mut Vec<Item>) {
    let Some(text) = node.get("text").and_then(Value::as_str) else {
        return;
    };
    let mut marks = Marks::default();
    let mut code = false;
    let mut link = None;
    for mark in node
        .get("marks")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        match node_type(mark) {
            "strong" => marks.strong = true,
            "em" => marks.em = true,
            "strike" => marks.strike = true,
            "code" => code = true,
            "link" => link = attr_str(mark, "href").map(str::to_string),
            _ => {}
        }
    }
    if code {
        items.push(Item::Code {
            text: text.to_string(),
            link,
        });
        return;
    }
    for (i, line) in text.replace("\r\n", "\n").split(['\n', '\r']).enumerate() {
        if i > 0 {
            items.push(Item::Break);
        }
        if !line.is_empty() {
            items.push(Item::Text {
                text: line.to_string(),
                marks,
                link: link.clone(),
            });
        }
    }
}

/// A card as its bare key when that re-parses as a key next to its
/// neighbouring text nodes (as markdown → ADF judges them), else its URL:
/// `ENG-7**x**` would come back as text, `<url>**x**` as a card.
fn card(url: &str, nodes: &[Value], i: usize) -> String {
    let before = i
        .checked_sub(1)
        .and_then(|p| text_of(nodes.get(p)))
        .and_then(|t| t.chars().next_back());
    let after = text_of(nodes.get(i + 1)).and_then(|t| t.chars().next());
    match smart_links::browse_key(url) {
        Some(key) if smart_links::key_stands_alone(before, after) => key.to_string(),
        _ => escape::text(url),
    }
}

/// A text node's text.
fn text_of(node: Option<&Value>) -> Option<&str> {
    node.filter(|n| node_type(n) == "text")?
        .get("text")?
        .as_str()
}

/// An inline card's URL; cards resolved from JSON-LD carry it in `data`.
fn card_url(node: &Value) -> Option<&str> {
    attr_str(node, "url").or_else(|| {
        node.get("attrs")?
            .get("data")?
            .get("url")
            .and_then(Value::as_str)
    })
}

/// `[attachment: name]`, from the most human label the media node has.
pub(super) fn attachment(node: &Value) -> String {
    let label = ["alt", "__fileName", "fileName", "filename", "url", "id"]
        .iter()
        .find_map(|key| attr_str(node, key).filter(|s| !s.is_empty()))
        .unwrap_or("file");
    format!("[attachment: {}]", escape::text(label))
}

/// A `date` node's day as `YYYY-MM-DD` (UTC). Jira sends the timestamp in
/// milliseconds as a string; a number is accepted too.
fn date(node: &Value) -> String {
    let timestamp = node.get("attrs").and_then(|a| a.get("timestamp"));
    let millis = match timestamp {
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        _ => None,
    };
    match (millis, timestamp) {
        (Some(ms), _) => iso_date(ms),
        (None, Some(Value::String(s))) => escape::text(s),
        _ => "[date]".to_string(),
    }
}

/// Days since the epoch to a civil date (Howard Hinnant's algorithm).
pub(super) fn iso_date(millis: i64) -> String {
    let days = millis.div_euclid(86_400_000);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
