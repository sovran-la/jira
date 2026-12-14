//! A read-only count of the issues in the project whose summary carries the
//! suite's prefix, from any run. Run it before and after the suite to check
//! the suite left the project as it found it:
//!
//! `cargo test --test live census -- --ignored --nocapture`

use crate::support::{Live, PREFIX};
use sovran_jira::jira::Request;
use sovran_jira::jira::issues::SearchPage;

/// The JQL that finds every issue any run of the suite wrote.
pub fn prefix_jql(project: &str) -> String {
    let phrase = PREFIX.trim_start_matches('[');
    format!("project = {project} AND summary ~ \"\\\"{phrase}\\\"\"")
}

#[test]
#[ignore = "read-only census; run by hand around the suite"]
fn census() {
    let Some(live) = Live::start("census") else {
        return;
    };
    let jql = prefix_jql(&live.project);
    let mut keys = Vec::new();
    let mut token: Option<String> = None;
    loop {
        let mut request = Request::get("/rest/api/3/search/jql")
            .query("jql", jql.as_str())
            .query("maxResults", "100")
            .query("fields", "summary");
        if let Some(token) = &token {
            request = request.query("nextPageToken", token.as_str());
        }
        let page: SearchPage = live
            .client
            .json("counting the suite's issues", &request)
            .unwrap_or_else(|err| panic!("{err}"));
        keys.extend(
            page.issues
                .iter()
                .filter_map(|issue| issue["key"].as_str().map(str::to_string)),
        );
        if !page.has_more() {
            break;
        }
        token = page.next_page_token.clone();
    }
    println!("census: {} issue(s) match {jql}", keys.len());
    if !keys.is_empty() {
        println!("census: {}", keys.join(", "));
    }
}
