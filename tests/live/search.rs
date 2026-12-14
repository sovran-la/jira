//! `jira_search` against the real site. Jira's search index trails writes,
//! so each check polls until it sees this run's issues, within a deadline.
//! Every query is limited to the project and this run's ID.

use crate::census::prefix_jql;
use crate::support::{Live, SEARCH_DEADLINE, ok, poll, run_id};
use serde_json::json;

#[test]
fn test_search_finds_this_runs_issues_one_line_each() {
    let Some(live) = Live::start("search") else {
        return;
    };
    let first = live.summary("searchable one");
    let second = live.summary("searchable two");
    let (a, _) = live.create(json!({"summary": first}));
    let (b, _) = live.create(json!({"summary": second}));
    let jql = format!(
        "project = {} AND summary ~ \"{}\" AND summary ~ \"searchable\" ORDER BY key ASC",
        live.project,
        run_id()
    );
    let reply = poll("both issues in search", SEARCH_DEADLINE, || {
        let reply = ok(live.call("jira_search", json!({"jql": jql})));
        (reply.lines().count() == 2).then_some(reply)
    });
    let lines: Vec<&str> = reply.lines().collect();
    for (line, (key, summary)) in lines.iter().zip([(&a, &first), (&b, &second)]) {
        assert!(line.starts_with(&format!("{key} | Task | ")), "{line}");
        assert!(line.ends_with(&format!(" | {summary}")), "{line}");
    }

    // Search may answer from a replica that is behind the one polled above,
    // so these poll too, for exactly what they expect.
    let more = [
        lines[0].to_string(),
        "More issues match than the 1 shown; narrow the JQL or raise `limit` (max 100)."
            .to_string(),
    ];
    poll(
        "the first issue and the more-match note",
        SEARCH_DEADLINE,
        || {
            let reply = ok(live.call("jira_search", json!({"jql": jql, "limit": 1})));
            (reply.lines().collect::<Vec<_>>() == more).then_some(())
        },
    );
    let with_labels = [lines[0].to_string(), "  labels: -".to_string()];
    poll("the first issue with its labels", SEARCH_DEADLINE, || {
        let args = json!({"jql": jql, "fields": ["labels"], "limit": 1});
        let reply = ok(live.call("jira_search", args));
        (reply.lines().take(2).collect::<Vec<_>>() == with_labels).then_some(())
    });

    // The census query (docs/live-tests.md) really finds the suite's issues.
    let census = format!(
        "{} AND summary ~ \"{}\"",
        prefix_jql(&live.project),
        run_id()
    );
    poll("the census query to see them", SEARCH_DEADLINE, || {
        let reply = ok(live.call("jira_search", json!({"jql": census, "limit": 100})));
        (reply.contains(&format!("{a} | ")) && reply.contains(&format!("{b} | "))).then_some(())
    });
}

#[test]
fn test_search_with_no_match_says_so() {
    let Some(live) = Live::start("search none") else {
        return;
    };
    let jql = format!(
        "project = {} AND summary ~ \"{}\" AND summary ~ \"nothingcarriesthisword\"",
        live.project,
        run_id()
    );
    assert_eq!(
        ok(live.call("jira_search", json!({"jql": jql}))),
        "No issues match that JQL."
    );
}
