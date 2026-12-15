//! The issue-level response shapes the `jira_*` tools read: issues and their
//! links, comments, transitions, issue types, link types and search pages.
//!
//! Tools fetch a [`Value`] (so `raw: true` can hand back exactly what Jira
//! sent) and read it through [`parse`] into these shapes for the summary.
//! As in [`super::types`], fields Jira may omit are `Option` or defaulted and
//! unknown fields are ignored.

use super::attachments::{Attachment, Watches, null_default};
use super::error::{Error, ErrorKind};
use super::types::User;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

#[cfg(test)]
mod tests;

/// Read `value` as `T`; a shape mismatch is [`ErrorKind::Decode`] under
/// `action`, the same error a typed [`super::Client::json`] call gives.
pub fn parse<T: DeserializeOwned>(action: &str, value: &Value) -> Result<T, Error> {
    T::deserialize(value).map_err(|err| Error::new(action, ErrorKind::Decode(err.to_string())))
}

/// Anything Jira names: issue types, statuses, priorities.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Named {
    #[serde(default)]
    pub name: String,
}

/// An issue as `GET /rest/api/3/issue/{key}` or a search returns it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Issue {
    /// The numeric issue ID, as a string.
    pub id: Option<String>,
    pub key: String,
    #[serde(default)]
    pub fields: IssueFields,
}

impl Issue {
    /// Whether `wanted` names this issue (see [`names`]).
    pub fn is(&self, wanted: &str) -> bool {
        names(&self.key, self.id.as_deref(), wanted)
    }
}

/// Whether `wanted`, as a tool argument takes it, names the issue with `key`
/// and `id`: the key in any case, or the numeric ID. Jira accepts either in
/// a path or a write, but reads back keys and IDs, never what was typed.
pub fn names(key: &str, id: Option<&str>, wanted: &str) -> bool {
    let wanted = wanted.trim();
    key.eq_ignore_ascii_case(wanted) || id.is_some_and(|id| id == wanted)
}

/// The fields the summaries render. Only those asked for (`fields=`) arrive.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct IssueFields {
    pub summary: Option<String>,
    pub issuetype: Option<Named>,
    pub status: Option<Named>,
    pub priority: Option<Named>,
    pub assignee: Option<User>,
    pub reporter: Option<User>,
    pub parent: Option<IssueRef>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub issuelinks: Vec<IssueLink>,
    /// ADF; rendered through [`crate::adf::adf_to_markdown`].
    pub description: Option<Value>,
    /// `YYYY-MM-DD`.
    pub duedate: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub components: Vec<Named>,
    #[serde(default, rename = "fixVersions", deserialize_with = "null_default")]
    pub fix_versions: Vec<Named>,
    pub watches: Option<Watches>,
    #[serde(default, rename = "attachment", deserialize_with = "null_default")]
    pub attachments: Vec<Attachment>,
    /// The issue's sub-tasks, each as a reference.
    #[serde(default, deserialize_with = "null_default")]
    pub subtasks: Vec<IssueRef>,
}

/// Another issue as a parent or link end carries it: an ID, a key and a few
/// fields.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct IssueRef {
    pub id: Option<String>,
    pub key: String,
    pub fields: Option<IssueRefFields>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct IssueRefFields {
    pub summary: Option<String>,
}

impl IssueRef {
    /// Whether `wanted` names this issue (see [`names`]).
    pub fn is(&self, wanted: &str) -> bool {
        names(&self.key, self.id.as_deref(), wanted)
    }

    pub fn summary(&self) -> Option<&str> {
        self.fields.as_ref()?.summary.as_deref()
    }
}

/// One entry of an issue's `issuelinks`, as seen from that issue: exactly one
/// of `inward_issue` and `outward_issue` is set, naming the other end. See
/// [`super::resolve`] for how an entry reads.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueLink {
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub link_type: LinkType,
    pub inward_issue: Option<IssueRef>,
    pub outward_issue: Option<IssueRef>,
}

/// An issue link type: `Blocks`, with outward `blocks` and inward
/// `is blocked by`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct LinkType {
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub inward: String,
    #[serde(default)]
    pub outward: String,
}

/// `GET /rest/api/3/issueLinkType`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkTypes {
    #[serde(default)]
    pub issue_link_types: Vec<LinkType>,
}

/// One page of `GET /rest/api/3/search/jql`. Issues stay JSON so fields the
/// caller asked for beyond the summary ones can still be read.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    #[serde(default)]
    pub issues: Vec<Value>,
    pub next_page_token: Option<String>,
    pub is_last: Option<bool>,
}

impl SearchPage {
    /// Whether Jira has more past this page: `isLast: false`, or a
    /// `nextPageToken` when `isLast` is absent.
    pub fn has_more(&self) -> bool {
        match self.is_last {
            Some(is_last) => !is_last,
            None => self.next_page_token.is_some(),
        }
    }
}

/// One page of `GET /rest/api/3/issue/{key}/comment`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct CommentPage {
    #[serde(default)]
    pub comments: Vec<Comment>,
    pub total: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Comment {
    pub id: Option<String>,
    pub author: Option<User>,
    /// ADF.
    pub body: Option<Value>,
    pub created: Option<String>,
}

/// `GET /rest/api/3/issue/{key}/transitions`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Transitions {
    #[serde(default)]
    pub transitions: Vec<Transition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Transition {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// The status the transition moves to.
    pub to: Option<Named>,
}

impl Transition {
    pub fn target(&self) -> &str {
        self.to.as_ref().map_or("", |to| to.name.as_str())
    }
}

/// `GET /rest/api/3/issue/createmeta/{project}/issuetypes`: the types the
/// signed-in account can create in that project. Jira's docs call the list
/// `issueTypes`; some sites send `values`, so both are read.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueTypes {
    #[serde(default, alias = "values")]
    pub issue_types: Vec<IssueType>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct IssueType {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub subtask: bool,
}

/// `POST /rest/api/3/issue` and `POST .../comment` both answer with an id,
/// and the issue create with its key.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Created {
    #[serde(default)]
    pub id: String,
    pub key: Option<String>,
}
