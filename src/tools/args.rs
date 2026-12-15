//! Reading tool arguments, and the input schemas that describe them.
//!
//! The server checks arguments against each tool's schema before a call, but
//! the tools don't rely on that: each parses its arguments into a struct
//! that refuses unknown fields and wrong types, so a bad call is a clear
//! error result whichever way it arrives. Optional text that is blank counts
//! as not given.

use super::Failure;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

/// `args` as `A`. A missing `arguments` (`null`) is an empty object.
pub(crate) fn parse<A: DeserializeOwned>(tool: &str, args: Value) -> Result<A, Failure> {
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args)
        .map_err(|err| Failure::Message(format!("Invalid arguments for {tool}: {err}")))
}

/// `value` trimmed, or an error naming the argument when it's blank.
pub(crate) fn required<'a>(name: &str, value: &'a str) -> Result<&'a str, Failure> {
    let value = value.trim();
    if value.is_empty() {
        return Err(Failure::Message(format!("`{name}` must not be empty")));
    }
    Ok(value)
}

/// `value` trimmed, or `None` when absent or blank.
pub(crate) fn optional(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// An issue key (`ENG-123`: a letter, letters/digits/underscores, a dash,
/// digits) or a numeric issue ID, trimmed. Checked because it goes into a
/// URL path.
pub(crate) fn issue_key<'a>(name: &str, value: &'a str) -> Result<&'a str, Failure> {
    let value = required(name, value)?;
    let valid = match value.rsplit_once('-') {
        Some((project, number)) => is_project_key(project) && is_digits(number),
        None => is_digits(value),
    };
    if valid {
        Ok(value)
    } else {
        Err(Failure::Message(format!(
            "`{name}` must be an issue key like ENG-123, got {value:?}"
        )))
    }
}

/// How a write names an issue checked by [`issue_key`]: `{"id": ...}` for a
/// numeric ID, `{"key": ...}` for a key.
pub(crate) fn issue_ref(value: &str) -> Value {
    if is_digits(value) {
        json!({"id": value})
    } else {
        json!({"key": value})
    }
}

/// A project key (`ENG`: a letter, then letters/digits/underscores) or a
/// numeric project ID, trimmed. Checked because it goes into a URL path.
pub(crate) fn project_key(value: &str) -> Result<&str, Failure> {
    let value = required("project", value)?;
    if is_project_key(value) || is_digits(value) {
        Ok(value)
    } else {
        Err(Failure::Message(format!(
            "`project` must be a project key like ENG, got {value:?}"
        )))
    }
}

fn is_project_key(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

/// The `raw` argument every tool takes.
fn raw_property() -> Value {
    json!({
        "type": "boolean",
        "default": false,
        "description": "Return Jira's JSON response instead of the compact summary. \
                        Only for when the summary leaves out something you need."
    })
}

/// An object schema with `properties` plus `raw`, `required` as given, and
/// no other properties allowed.
pub(crate) fn schema(properties: Value, required: &[&str]) -> Value {
    let mut properties: Map<String, Value> = match properties {
        Value::Object(map) => map,
        other => panic!("tool schema properties must be an object, got {other}"),
    };
    properties.insert("raw".into(), raw_property());
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

/// The shared `assignee` property of create and edit, then `extra`.
pub(crate) fn assignee_property(extra: &str) -> Value {
    json!({
        "type": "string",
        "description": format!(
            "Who to assign: `me`, an email, a full display name, or an Atlassian account \
             ID. A name that matches no one exactly, or several people, is an error listing \
             the candidates.{extra}"
        )
    })
}

/// The shared `labels` property of create and edit.
pub(crate) fn labels_property(what: &str) -> Value {
    json!({
        "type": "array",
        "items": {"type": "string"},
        "description": format!("Labels{what}. Jira labels can't contain spaces.")
    })
}

/// What markdown → ADF turns into smart links (see [`crate::adf`]): keys
/// whose project prefix isn't configured stay text, so `UTF-8` isn't a card.
pub(crate) const SMART_LINKS: &str = "Issue keys of the configured projects, and full \
browse URLs on the Jira site, become smart links.";

/// A markdown text property: `what`, then [`SMART_LINKS`].
pub(crate) fn markdown_property(what: &str) -> Value {
    json!({"type": "string", "description": format!("{what} {SMART_LINKS}")})
}

/// Labels trimmed, blanks dropped. An empty list is kept: on edit it clears
/// the labels.
pub(crate) fn labels(labels: Vec<String>) -> Vec<String> {
    labels
        .into_iter()
        .map(|label| label.trim().to_string())
        .filter(|label| !label.is_empty())
        .collect()
}
