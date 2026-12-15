//! Flattening ADF inline nodes into [`Item`]s for [`super::inline_md`],
//! including the readable stand-ins for nodes markdown has no syntax for
//! (mentions, emoji, dates, status lozenges, media, smart links).

use serde_json::Value;

use super::{attr_str, card_md, children, escape, node_type};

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

impl Marks {
    pub(super) const ALL: Marks = Marks {
        strong: true,
        em: true,
        strike: true,
    };

    pub(super) fn has(self, mark: Mark) -> bool {
        match mark {
            Mark::Strong => self.strong,
            Mark::Em => self.em,
            Mark::Strike => self.strike,
        }
    }

    pub(super) fn set(&mut self, mark: Mark) {
        match mark {
            Mark::Strong => self.strong = true,
            Mark::Em => self.em = true,
            Mark::Strike => self.strike = true,
        }
    }

    /// The marks of `self` that `other` does not have.
    pub(super) fn without(self, other: Marks) -> Marks {
        Marks {
            strong: self.strong && !other.strong,
            em: self.em && !other.em,
            strike: self.strike && !other.strike,
        }
    }
}

/// One of the [`Marks`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    Strong,
    Em,
    Strike,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Item {
    Text {
        text: String,
        marks: Marks,
        link: Option<String>,
        /// Where the text node sits: its index in the rendered nodes, then
        /// in each `content` below. `None` for text the renderer adds.
        origin: Option<Vec<usize>>,
    },
    Code {
        text: String,
        link: Option<String>,
    },
    /// Markdown already written and escaped: a mention, emoji, card, ...
    Raw(String),
    /// A readable stand-in in brackets, `[DONE]`, holding the escaped text
    /// inside them. The writer escapes the brackets too where what follows
    /// would make them link syntax.
    Label(String),
    Break,
}

impl Item {
    pub(super) fn link(&self) -> Option<&str> {
        match self {
            Item::Text { link, .. } | Item::Code { link, .. } => link.as_deref(),
            Item::Raw(_) | Item::Label(_) | Item::Break => None,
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

/// Flattens `nodes`, found at `path` (empty for the top level).
pub(super) fn flatten(nodes: &[Value], items: &mut Vec<Item>, path: &mut Vec<usize>) {
    if path.len() > MAX_DEPTH {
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
        path.push(i);
        match kind {
            "text" => text(node, items, path),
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
                    items.push(Item::Raw(card_md::card(url, nodes, i)));
                }
            }
            "date" => items.push(date(node)),
            "status" => {
                let label = attr_str(node, "text").unwrap_or("").to_uppercase();
                items.push(Item::Label(escape::text(&label)));
            }
            "media" | "mediaInline" => items.push(Item::Label(attachment_label(node))),
            // Template hint text, not content.
            "placeholder" => {}
            "caption" => {
                items.push(Item::Text {
                    text: " ".to_string(),
                    marks: Marks::default(),
                    link: None,
                    origin: None,
                });
                flatten(children(node), items, path);
            }
            _ => match node.get("content").and_then(Value::as_array) {
                Some(content) => flatten(content, items, path),
                None => text(node, items, path),
            },
        }
        path.pop();
    }
}

/// A text node (or any node with a `text` string), split on newlines.
fn text(node: &Value, items: &mut Vec<Item>, path: &[usize]) {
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
                origin: Some(path.to_vec()),
            });
        }
    }
}

/// Removes `drop` from the marks of the node at `path` (as in
/// [`Item::Text`]'s `origin`) in `nodes`.
pub(super) fn unmark(nodes: &mut [Value], path: &[usize], drop: Marks) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    let mut node = nodes.get_mut(*first);
    for i in rest {
        node = node
            .and_then(|n| n.get_mut("content"))
            .and_then(|c| c.get_mut(*i));
    }
    let Some(node) = node.and_then(Value::as_object_mut) else {
        return;
    };
    if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
        marks.retain(|m| match node_type(m) {
            "strong" => !drop.strong,
            "em" => !drop.em,
            "strike" => !drop.strike,
            _ => true,
        });
        // As markdown → ADF writes plain text, so neighbours compare equal.
        if marks.is_empty() {
            node.remove("marks");
        }
    }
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
    format!("[{}]", attachment_label(node))
}

/// `attachment: name`, escaped.
fn attachment_label(node: &Value) -> String {
    let label = ["alt", "__fileName", "fileName", "filename", "url", "id"]
        .iter()
        .find_map(|key| attr_str(node, key).filter(|s| !s.is_empty()))
        .unwrap_or("file");
    format!("attachment: {}", escape::text(label))
}

/// A `date` node's day as `YYYY-MM-DD` (UTC). Jira sends the timestamp in
/// milliseconds as a string; a number is accepted too.
fn date(node: &Value) -> Item {
    let timestamp = node.get("attrs").and_then(|a| a.get("timestamp"));
    let millis = match timestamp {
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        _ => None,
    };
    match (millis, timestamp) {
        (Some(ms), _) => Item::Raw(iso_date(ms)),
        (None, Some(Value::String(s))) => Item::Raw(escape::text(s)),
        _ => Item::Label("date".to_string()),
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
