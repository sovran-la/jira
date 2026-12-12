//! Typed calls for what `install` and `health` need. Tools build their own
//! [`Request`]s and go through [`Client::json`].

use super::client::Client;
use super::error::Error;
use super::transport::Request;
use super::types::{
    BROWSE_PROJECTS, CREATE_ISSUES, MyPermissions, Project, ProjectPage, ServerInfo, User,
};

#[cfg(test)]
mod tests;

impl Client {
    /// `GET /rest/api/3/serverInfo`. Works on an unauthenticated transport.
    pub fn server_info(&self) -> Result<ServerInfo, Error> {
        self.json(
            "checking the Jira site",
            &Request::get("/rest/api/3/serverInfo"),
        )
    }

    /// `GET /rest/api/3/myself`: who the email and token belong to.
    pub fn myself(&self) -> Result<User, Error> {
        self.json(
            "checking who the API token belongs to",
            &Request::get("/rest/api/3/myself"),
        )
    }

    /// `GET /rest/api/3/project/search?query=<query>`: projects whose key or
    /// name matches, first page only.
    pub fn search_projects(&self, query: &str) -> Result<ProjectPage, Error> {
        self.json(
            &format!("looking up project {query:?}"),
            &Request::get("/rest/api/3/project/search").query("query", query),
        )
    }

    /// `GET /rest/api/3/project/search?keys=<KEY>`: the project whose key is
    /// exactly `key` (any case), filtered by Jira, so it is found however many
    /// projects a `query` search would match. `None` when there is no such
    /// project or it isn't visible to this account.
    pub fn project_by_key(&self, key: &str) -> Result<Option<Project>, Error> {
        let key = key.to_uppercase();
        let page: ProjectPage = self.json(
            &format!("looking up project key {key:?}"),
            &Request::get("/rest/api/3/project/search").query("keys", key.as_str()),
        )?;
        Ok(page.values.into_iter().find(|p| p.key == key))
    }

    /// `GET /rest/api/3/mypermissions?projectKey=<key>&permissions=BROWSE_PROJECTS,CREATE_ISSUES`.
    pub fn my_permissions(&self, project_key: &str) -> Result<MyPermissions, Error> {
        self.json(
            &format!("checking your permissions in {project_key}"),
            &Request::get("/rest/api/3/mypermissions")
                .query("projectKey", project_key)
                .query("permissions", format!("{BROWSE_PROJECTS},{CREATE_ISSUES}")),
        )
    }
}
