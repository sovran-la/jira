//! A read-only count of the issues in the project whose summary carries the
//! suite's prefix, from any run. Run it before and after the suite to check
//! the suite left the project as it found it:
//!
//! `cargo test --test live census -- --ignored --nocapture`

use crate::support::{Live, PREFIX, search_all};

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
    let issues = search_all(&live.client, "counting the suite's issues", &jql, "summary")
        .unwrap_or_else(|err| panic!("{err}"));
    let keys: Vec<&str> = issues
        .iter()
        .filter_map(|issue| issue["key"].as_str())
        .collect();
    println!("census: {} issue(s) match {jql}", keys.len());
    if !keys.is_empty() {
        println!("census: {}", keys.join(", "));
    }
}
