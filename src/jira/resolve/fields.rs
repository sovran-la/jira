//! Priority, component and fix version names turned into the IDs Jira
//! takes, checked against what the issue can actually hold: an existing
//! issue's `editmeta`, or for a new one the `createmeta` of its project and
//! issue type.
//!
//! A field missing from that metadata means the project doesn't use it, and
//! is reported as that, not as a value that doesn't exist.

use super::ResolveError;
use crate::jira::Request;
use crate::jira::client::Client;
use serde_json::Value;

/// Fields asked for per `createmeta` page; Jira's own cap is 200.
pub const CREATEMETA_PAGE: usize = 200;

/// The most `createmeta` pages read; no issue type has 2,000 fields.
pub const CREATEMETA_PAGES: usize = 10;

/// The fields one issue (or one project and issue type) can take, by field
/// ID, with the values each allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldMeta {
    /// Who the metadata is for, as messages name it: `ENG-1`, or
    /// `a new Task in ENG`.
    pub scope: String,
    fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Field {
    id: String,
    allowed: Vec<Allowed>,
}

/// How messages name a field: `one` for a single value (`fix version`),
/// `field` for the field itself (`fix versions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Label {
    pub one: &'static str,
    pub field: &'static str,
}

/// One value a field allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowed {
    pub id: String,
    pub name: String,
}

/// `GET /rest/api/3/issue/{key}/editmeta`: what `key` can be edited to.
pub fn editmeta(client: &Client, key: &str) -> Result<FieldMeta, ResolveError> {
    let value: Value = client.json(
        &format!("reading which fields {key} can take"),
        &Request::get(format!("/rest/api/3/issue/{key}/editmeta")),
    )?;
    // `{"fields": {"priority": {"allowedValues": [...]}, ...}}`
    let fields = value
        .get("fields")
        .and_then(Value::as_object)
        .map(|fields| {
            fields
                .iter()
                .map(|(id, field)| Field::read(id, field))
                .collect()
        })
        .unwrap_or_default();
    Ok(FieldMeta {
        scope: key.to_string(),
        fields,
    })
}

/// `GET /rest/api/3/issue/createmeta/{project}/issuetypes/{type_id}`: what a
/// new issue of that type in `project` can be created with. Paged; every
/// page is read, up to [`CREATEMETA_PAGES`].
pub fn createmeta(
    client: &Client,
    project: &str,
    type_id: &str,
    type_name: &str,
) -> Result<FieldMeta, ResolveError> {
    let action = format!("reading which fields a new {type_name} in {project} can take");
    let mut fields = Vec::new();
    for _ in 0..CREATEMETA_PAGES {
        let value: Value = client.json(
            &action,
            &Request::get(format!(
                "/rest/api/3/issue/createmeta/{project}/issuetypes/{type_id}"
            ))
            .query("startAt", fields.len().to_string())
            .query("maxResults", CREATEMETA_PAGE.to_string()),
        )?;
        // `{"fields": [{"fieldId": "priority", "allowedValues": [...]}], "total": n}`;
        // some sites call the list `values`, as with the issue types.
        let page: Vec<Field> = ["fields", "values"]
            .iter()
            .find_map(|name| value.get(*name).and_then(Value::as_array))
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| {
                        let id = entry
                            .get("fieldId")
                            .or_else(|| entry.get("key"))
                            .and_then(Value::as_str)?;
                        Some(Field::read(id, entry))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let read = page.len();
        fields.extend(page);
        let total = value.get("total").and_then(Value::as_u64);
        let more = total.is_some_and(|total| (fields.len() as u64) < total);
        if read == 0 || !more {
            break;
        }
    }
    Ok(FieldMeta {
        scope: format!("a new {type_name} in {project}"),
        fields,
    })
}

impl Field {
    fn read(id: &str, field: &Value) -> Self {
        let allowed = field
            .get("allowedValues")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| {
                        let id = value.get("id").and_then(Value::as_str)?;
                        let name = value
                            .get("name")
                            .or_else(|| value.get("value"))
                            .and_then(Value::as_str)?;
                        Some(Allowed {
                            id: id.to_string(),
                            name: name.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            id: id.to_string(),
            allowed,
        }
    }
}

impl FieldMeta {
    /// Built from parts, for tests and callers that already hold the
    /// metadata: `fields` pairs a field ID with its allowed `(id, name)`s.
    pub fn new(scope: &str, fields: &[(&str, &[(&str, &str)])]) -> Self {
        Self {
            scope: scope.to_string(),
            fields: fields
                .iter()
                .map(|(id, allowed)| Field {
                    id: id.to_string(),
                    allowed: allowed
                        .iter()
                        .map(|(id, name)| Allowed {
                            id: id.to_string(),
                            name: name.to_string(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// Whether field `id` is in the metadata at all.
    pub fn has(&self, id: &str) -> bool {
        self.fields.iter().any(|field| field.id == id)
    }

    /// Field `id`, or the error saying the project doesn't use it. `field`
    /// is how a person names it: `priority`, `fix versions`.
    pub fn require(&self, id: &str, field: &str) -> Result<(), ResolveError> {
        if self.has(id) {
            Ok(())
        } else {
            Err(ResolveError::Unresolved(format!(
                "{} has no {field} field: Jira doesn't list one for it, so its project \
                 doesn't use {field}",
                self.scope
            )))
        }
    }

    /// The one value of field `id` named `name`, exactly but ignoring case
    /// and surrounding space. None, or several, is an error listing the
    /// values allowed.
    pub fn one(&self, id: &str, label: Label, name: &str) -> Result<Allowed, ResolveError> {
        self.require(id, label.field)?;
        let one = label.one;
        let allowed = self.allowed(id);
        let wanted = name.trim();
        let found: Vec<&Allowed> = allowed
            .iter()
            .filter(|value| value.name.trim().eq_ignore_ascii_case(wanted))
            .collect();
        match found.as_slice() {
            [only] => Ok((*only).clone()),
            [] if allowed.is_empty() => Err(ResolveError::Unresolved(format!(
                "no {one} is named {wanted:?}: Jira offers no {one} values for {}",
                self.scope
            ))),
            [] => Err(ResolveError::Unresolved(format!(
                "no {one} is named {wanted:?} for {}. The values allowed are:\n{}",
                self.scope,
                list(allowed)
            ))),
            several => Err(ResolveError::Unresolved(format!(
                "{wanted:?} matches more than one {one} for {}; rename one in Jira to \
                 tell them apart:\n{}",
                self.scope,
                list(several.iter().copied())
            ))),
        }
    }

    /// Each of `names` through [`FieldMeta::one`], repeats dropped, in the
    /// order given. An empty list is fine (it clears the field on edit), but
    /// the field must still be one the project uses.
    pub fn many(
        &self,
        id: &str,
        label: Label,
        names: &[String],
    ) -> Result<Vec<Allowed>, ResolveError> {
        self.require(id, label.field)?;
        let mut found: Vec<Allowed> = Vec::new();
        for name in names {
            let value = self.one(id, label, name)?;
            if !found.iter().any(|seen| seen.id == value.id) {
                found.push(value);
            }
        }
        Ok(found)
    }

    fn allowed(&self, id: &str) -> &[Allowed] {
        self.fields
            .iter()
            .find(|field| field.id == id)
            .map_or(&[], |field| field.allowed.as_slice())
    }
}

/// `- High` lines, with the ID where two names differ only in case.
fn list<'a>(values: impl IntoIterator<Item = &'a Allowed>) -> String {
    let values: Vec<&Allowed> = values.into_iter().collect();
    values
        .iter()
        .map(|value| {
            let twin = values
                .iter()
                .filter(|other| other.name.eq_ignore_ascii_case(&value.name))
                .count()
                > 1;
            if twin {
                format!("- {} (ID {})", value.name, value.id)
            } else {
                format!("- {}", value.name)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
