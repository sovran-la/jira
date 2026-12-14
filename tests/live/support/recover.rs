//! Finding the issues a create made when its reply didn't say. Recording is
//! only ever from a `jira_create` reply ([`record_created`]), or from a search
//! for the exact summary a create sent ([`find_created`]), which carries the
//! run ID: nothing else can put a key in the guard.

use super::{Cleanup, created_key, poll, run_id};
use serde_json::Value;
use sovran_jira::jira::issues::SearchPage;
use sovran_jira::jira::{Client, Error, Request};
use std::time::Duration;

/// Record the key `tool`'s `reply` names, if `tool` is `jira_create`. Any
/// other tool's reply is never parsed: a search or a view can quote another
/// issue's summary, `Created OPS-9 ...` included.
pub fn record_created(cleanup: &Cleanup, tool: &str, reply: &str) -> Option<String> {
    if tool != "jira_create" {
        return None;
    }
    let key = created_key(reply)?;
    cleanup.record(&key);
    Some(key)
}

/// JQL for this run's issues in `project`: the run ID is one word to Jira's
/// text search, so this matches no other run's issues and nobody else's.
pub fn run_jql(project: &str) -> String {
    format!("project = {project} AND summary ~ \"{}\"", run_id())
}

/// Every issue `jql` matches, following `nextPageToken`, with `fields`.
pub fn search_all(
    client: &Client,
    action: &str,
    jql: &str,
    fields: &str,
) -> Result<Vec<Value>, Error> {
    let mut issues = Vec::new();
    let mut token: Option<String> = None;
    loop {
        let mut request = Request::get("/rest/api/3/search/jql")
            .query("jql", jql)
            .query("maxResults", "100")
            .query("fields", fields);
        if let Some(token) = &token {
            request = request.query("nextPageToken", token.as_str());
        }
        let page: SearchPage = client.json(action, &request)?;
        issues.extend(page.issues.iter().cloned());
        if !page.has_more() {
            return Ok(issues);
        }
        token = page.next_page_token.clone();
    }
}

/// The keys of the `issues` whose summary is exactly `summary`. Jira's text
/// search matches words, so a search for the run ID finds every issue of
/// the run; only an exact match is the create being looked for.
pub fn matching_keys(issues: &[Value], summary: &str) -> Vec<String> {
    issues
        .iter()
        .filter(|issue| issue["fields"]["summary"].as_str() == Some(summary))
        .filter_map(|issue| issue["key"].as_str().map(str::to_string))
        .collect()
}

/// Search `project` for this run's issues until one has exactly `summary`,
/// for at most `deadline` (the index lags writes), and return the keys of all
/// that do. `summary` must carry the run ID (see [`super::Live::summary`]).
/// A failed search is tried again. Panics, naming `why`, when none turns up
/// in time.
#[track_caller]
pub fn find_created(
    client: &Client,
    project: &str,
    summary: &str,
    deadline: Duration,
    why: &str,
) -> Vec<String> {
    assert!(
        summary.contains(run_id()),
        "{summary:?} doesn't carry the run ID"
    );
    let jql = run_jql(project);
    let what = format!("an issue named {summary:?} ({why})");
    poll(&what, deadline, || {
        // The create may have failed on a passing fault; so may this.
        let issues = search_all(client, "looking for a create's issue", &jql, "summary")
            .inspect_err(|err| eprintln!("{err}"))
            .ok()?;
        let keys = matching_keys(&issues, summary);
        (!keys.is_empty()).then_some(keys)
    })
}
