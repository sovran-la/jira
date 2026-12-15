//! The compact text the tools return by default: one line per issue, the
//! view header, link phrases, people and dates.

use crate::jira::attachments::Attachment;
use crate::jira::issues::{Issue, IssueLink, LinkType, Named};
use crate::jira::resolve::{self, Direction};
use crate::jira::types::User;
use serde_json::Value;

/// The fields [`issue_line`] reads; search and read-backs ask for these.
pub const LINE_FIELDS: [&str; 4] = ["summary", "issuetype", "status", "assignee"];

/// `ENG-1 | Bug | In Progress | Ada Lovelace | Fix the login page`.
pub fn issue_line(issue: &Issue) -> String {
    let fields = &issue.fields;
    format!(
        "{} | {} | {} | {} | {}",
        issue.key,
        named(fields.issuetype.as_ref()),
        named(fields.status.as_ref()),
        person(fields.assignee.as_ref(), "Unassigned"),
        fields.summary.as_deref().unwrap_or("")
    )
}

/// A type, status or priority's name, or `-` when absent.
pub fn named(value: Option<&Named>) -> &str {
    value
        .map(|named| named.name.as_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("-")
}

/// A user's display name, or `missing` when there is none.
pub fn person<'a>(user: Option<&'a User>, missing: &'a str) -> &'a str {
    user.map(|user| user.display_name.as_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(missing)
}

/// How a link entry reads from the issue listing it:
/// `blocks ENG-2 Fix the login page`, or `is blocked by ENG-3`.
pub fn link_line(entry: &IssueLink) -> Option<String> {
    let (direction, other) = resolve::reading(entry)?;
    let phrase = resolve::phrase(&entry.link_type, direction);
    let mut line = format!("{phrase} {}", other.key);
    if let Some(summary) = other.summary() {
        line.push(' ');
        line.push_str(summary);
    }
    Some(line)
}

/// "`from` <phrase> `to`" for a direction of a link type, for messages.
pub fn link_sentence(from: &str, entry_type: &LinkType, direction: Direction, to: &str) -> String {
    format!("{from} {} {to}", resolve::phrase(entry_type, direction))
}

/// `<site>/browse/KEY`.
pub fn browse_url(site: &str, key: &str) -> String {
    format!("{}/browse/{key}", site.trim_end_matches('/'))
}

/// Jira's `2026-12-01T10:00:00.000+0000` as `2026-12-01 10:00`; anything
/// shorter or odd is shown as it came.
pub fn when(timestamp: &str) -> String {
    match (timestamp.get(..10), timestamp.get(11..16)) {
        (Some(date), Some(time)) if timestamp.as_bytes()[10] == b'T' => format!("{date} {time}"),
        _ => timestamp.to_string(),
    }
}

/// A field of any shape on one line: text and numbers as they are; objects
/// by their display name, name, value or key; arrays joined with `, `; ADF
/// as one line of markdown; `null` as `-`.
pub fn field_value(value: &Value) -> String {
    match value {
        Value::Null => "-".into(),
        Value::String(text) => text.clone(),
        Value::Bool(_) | Value::Number(_) => value.to_string(),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(field_value).collect();
            if items.is_empty() {
                "-".into()
            } else {
                items.join(", ")
            }
        }
        Value::Object(map) => {
            if map.get("type").and_then(Value::as_str) == Some("doc") {
                let text = crate::adf::adf_to_markdown(value);
                return text.split_whitespace().collect::<Vec<_>>().join(" ");
            }
            ["displayName", "name", "value", "key"]
                .iter()
                .find_map(|key| map.get(*key).and_then(Value::as_str))
                .map_or_else(|| value.to_string(), str::to_string)
        }
    }
}

/// Jira's JSON, pretty-printed, for `raw: true`.
pub fn raw(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

/// `raw: true` on a call Jira answers with an empty 204/201: there is no
/// JSON to return, so say that rather than invent some.
pub fn raw_no_content(what: &str) -> String {
    format!("Jira answered {what} with no content (a 2xx with an empty body).")
}

/// A size in bytes as people read it: `512 bytes`, `1.5 KB`, `2.1 MB`,
/// `1.0 GB`, counting in 1024s.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 3] = ["KB", "MB", "GB"];
    if bytes < 1024 {
        return if bytes == 1 {
            "1 byte".into()
        } else {
            format!("{bytes} bytes")
        };
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// `report.pdf (2.1 MB, ID 10001)`.
pub fn attachment_line(attachment: &Attachment) -> String {
    let size = attachment.size.map_or_else(|| "size unknown".into(), size);
    format!("{} ({size}, ID {})", attachment.filename, attachment.id)
}
