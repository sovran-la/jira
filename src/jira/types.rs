//! The response shapes this crate reads. Fields Jira may omit are `Option` or
//! defaulted, and unknown fields are ignored, so a new field on Jira's side
//! never breaks a call.

use serde::Deserialize;
use std::collections::BTreeMap;

/// `GET /rest/api/3/serverInfo`, which answers without auth.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub base_url: Option<String>,
    /// `Cloud` on Jira Cloud; `Server` or `DataCenter` elsewhere.
    pub deployment_type: Option<String>,
    pub version: Option<String>,
    pub server_title: Option<String>,
}

impl ServerInfo {
    /// `deploymentType` is `Cloud`. The plan checks this rather than the
    /// `atlassian.net` suffix so Cloud sites on custom domains still work.
    pub fn is_cloud(&self) -> bool {
        self.deployment_type.as_deref() == Some("Cloud")
    }
}

/// A Jira user: `GET /rest/api/3/myself`, `user/search` entries, assignees.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub account_id: String,
    #[serde(default)]
    pub display_name: String,
    /// Hidden by the user's profile visibility settings more often than not.
    pub email_address: Option<String>,
    pub active: Option<bool>,
}

/// A project as `project/search` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub key: String,
    pub name: String,
}

/// One page of `GET /rest/api/3/project/search`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPage {
    #[serde(default)]
    pub values: Vec<Project>,
    pub is_last: Option<bool>,
    pub total: Option<u64>,
    pub start_at: Option<u64>,
    pub max_results: Option<u64>,
}

/// `GET /rest/api/3/mypermissions`: each asked-for key, and whether the
/// signed-in account has it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct MyPermissions {
    #[serde(default)]
    pub permissions: BTreeMap<String, Permission>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Permission {
    #[serde(default)]
    pub have_permission: bool,
}

impl MyPermissions {
    /// Whether `key` (e.g. `BROWSE_PROJECTS`) is held. A key Jira didn't
    /// return counts as not held.
    pub fn has(&self, key: &str) -> bool {
        self.permissions
            .get(key)
            .is_some_and(|permission| permission.have_permission)
    }

    pub fn can_browse(&self) -> bool {
        self.has(BROWSE_PROJECTS)
    }

    pub fn can_create_issues(&self) -> bool {
        self.has(CREATE_ISSUES)
    }
}

pub const BROWSE_PROJECTS: &str = "BROWSE_PROJECTS";
pub const CREATE_ISSUES: &str = "CREATE_ISSUES";
