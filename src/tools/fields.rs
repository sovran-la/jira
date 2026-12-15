//! The fields `jira_create` and `jira_edit` share beyond 0.1's: priority,
//! due date, components and fix versions. Names are resolved against the
//! issue's metadata (see [`crate::jira::resolve::FieldMeta`]), which is only
//! fetched when one of them is given, so a 0.1 call sends exactly what it
//! did.

use super::Failure;
use crate::jira::resolve::{FieldMeta, Label, ResolveError};
use serde_json::{Map, Value, json};

const PRIORITY: Label = Label {
    one: "priority",
    field: "priority",
};
const COMPONENTS: Label = Label {
    one: "component",
    field: "components",
};
const FIX_VERSIONS: Label = Label {
    one: "fix version",
    field: "fix versions",
};

/// What clears a due date (and an assignee) on edit.
pub const NONE: &str = "none";

/// The new fields as a call gave them. Blank text counts as not given.
#[derive(Debug, Default)]
pub(crate) struct Extra<'a> {
    pub priority: Option<&'a str>,
    pub due_date: Option<&'a str>,
    pub components: Option<&'a [String]>,
    pub fix_versions: Option<&'a [String]>,
}

/// A due date checked before anything is sent: a date, or (on edit) none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DueDate {
    On(String),
    Clear,
}

impl<'a> Extra<'a> {
    pub fn is_empty(&self) -> bool {
        self.priority.is_none()
            && self.due_date.is_none()
            && self.components.is_none()
            && self.fix_versions.is_none()
    }

    /// Whether anything needs looking up in the metadata. On create, an
    /// empty list sets nothing, so it needs nothing either.
    pub fn needs_meta(&self, editing: bool) -> bool {
        let list = |names: Option<&[String]>| names.is_some_and(|n| editing || !n.is_empty());
        self.priority.is_some()
            || self.due_date.is_some()
            || list(self.components)
            || list(self.fix_versions)
    }

    /// Check what can be checked without Jira: the due date's form.
    pub fn due_date(&self, editing: bool) -> Result<Option<DueDate>, Failure> {
        self.due_date
            .map(|value| due_date(value, editing))
            .transpose()
    }

    /// Resolve every given field against `meta` and add it to `fields`.
    /// Returns, per field sent, its JSON key and how it reads in a reply.
    /// An empty list clears the field when `editing`; on create it sets
    /// nothing and isn't sent.
    pub fn apply(
        &self,
        meta: &FieldMeta,
        due: Option<&DueDate>,
        editing: bool,
        fields: &mut Map<String, Value>,
    ) -> Result<Vec<(String, String)>, ResolveError> {
        let mut said = Vec::new();
        if let Some(name) = self.priority {
            let value = meta.one("priority", PRIORITY, name)?;
            fields.insert("priority".into(), json!({"id": value.id}));
            said.push(("priority".into(), format!("priority ({})", value.name)));
        }
        if let Some(due) = due {
            meta.require("duedate", "due date")?;
            let (value, text) = match due {
                DueDate::On(date) => (json!(date), format!("due date ({date})")),
                DueDate::Clear => (Value::Null, "due date (cleared)".to_string()),
            };
            fields.insert("duedate".into(), value);
            said.push(("duedate".into(), text));
        }
        for (names, id, label) in [
            (self.components, "components", COMPONENTS),
            (self.fix_versions, "fixVersions", FIX_VERSIONS),
        ] {
            let Some(names) = names else { continue };
            if names.is_empty() && !editing {
                continue;
            }
            let values = meta.many(id, label, names)?;
            let ids: Vec<Value> = values.iter().map(|v| json!({"id": v.id})).collect();
            fields.insert(id.into(), Value::Array(ids));
            let text = if values.is_empty() {
                format!("{} (cleared)", label.field)
            } else {
                let names: Vec<&str> = values.iter().map(|v| v.name.as_str()).collect();
                format!("{} ({})", label.field, names.join(", "))
            };
            said.push((id.into(), text));
        }
        Ok(said)
    }
}

/// `YYYY-MM-DD` naming a real calendar day, or `none` when `editing`.
pub(crate) fn due_date(value: &str, editing: bool) -> Result<DueDate, Failure> {
    let value = value.trim();
    if value.eq_ignore_ascii_case(NONE) {
        return if editing {
            Ok(DueDate::Clear)
        } else {
            Err(Failure::Message(
                "`due_date` can't be `none` on a new issue; leave it out instead".into(),
            ))
        };
    }
    if is_calendar_date(value) {
        Ok(DueDate::On(value.to_string()))
    } else {
        let clear = if editing {
            ", or `none` to clear it"
        } else {
            ""
        };
        Err(Failure::Message(format!(
            "`due_date` must be a date written YYYY-MM-DD, like 2027-01-15{clear}; got \
             {value:?}. Work out the date first; this tool doesn't read phrases like \
             \"next friday\"."
        )))
    }
}

/// Exactly `YYYY-MM-DD` (four, two and two digits) naming a day that exists
/// in the Gregorian calendar, leap days included.
pub(crate) fn is_calendar_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    let shape = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && [0..4, 5..7, 8..10]
            .into_iter()
            .all(|range| bytes[range].iter().all(u8::is_ascii_digit));
    if !shape {
        return false;
    }
    let number = |range: std::ops::Range<usize>| value[range].parse::<u32>().unwrap_or(0);
    let (year, month, day) = (number(0..4), number(5..7), number(8..10));
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    year >= 1 && (1..=days).contains(&day)
}

/// The schema properties both tools add. `editing` adds the clearing forms.
pub(crate) fn properties(editing: bool) -> [(&'static str, Value); 4] {
    let (due_extra, list_extra) = if editing {
        (
            ", or `none` to clear it",
            "; replaces the current ones, and [] removes them all",
        )
    } else {
        ("", "")
    };
    [
        (
            "priority",
            json!({
                "type": "string",
                "description": "Priority name as the site has it (e.g. High, Lowest), any \
                                case. An unknown name is an error listing the allowed ones."
            }),
        ),
        (
            "due_date",
            json!({
                "type": "string",
                "description": format!(
                    "Due date as YYYY-MM-DD, e.g. 2027-01-15{due_extra}. Only real calendar \
                     dates; turn phrases like \"next Friday\" into a date first."
                )
            }),
        ),
        (
            "components",
            json!({
                "type": "array",
                "items": {"type": "string"},
                "description": format!(
                    "Component names, any case{list_extra}. An unknown name is an error \
                     listing the project's components."
                )
            }),
        ),
        (
            "fix_versions",
            json!({
                "type": "array",
                "items": {"type": "string"},
                "description": format!(
                    "Fix version names, any case{list_extra}. An unknown name is an error \
                     listing the project's versions."
                )
            }),
        ),
    ]
}
