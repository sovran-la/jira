//! The recovery helpers, offline: only a create's reply is ever recorded, and
//! the summary fallback finds exactly this run's issue and nothing else.

use super::search_all;
use super::{Cleanup, PREFIX, find_created, matching_keys, record_created, run_id, run_jql};
use serde_json::{Value, json};
use sovran_jira::jira::fake::FakeJira;
use sovran_jira::jira::{Method, Request};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

const SEARCH: &str = "/rest/api/3/search/jql";

fn summary(what: &str) -> String {
    format!("{PREFIX} {}] create: {what}", run_id())
}

fn issue(key: &str, summary: &str) -> Value {
    json!({"key": key, "fields": {"summary": summary}})
}

fn page(issues: &[Value]) -> Value {
    json!({"issues": issues, "isLast": true})
}

fn panic_message(f: impl FnOnce()) -> String {
    let panic = catch_unwind(AssertUnwindSafe(f)).expect_err("should panic");
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default()
}

#[test]
fn test_only_a_create_reply_is_ever_recorded() {
    let fake = FakeJira::new();
    let cleanup = Cleanup::new(fake.client());
    let foreign = [
        (
            "jira_search",
            "OPS-3 | Task | To Do | Created OPS-9 by mistake",
        ),
        ("jira_search", r#"{"issues": [{"key": "OPS-77"}]}"#),
        ("jira_view", r#"{"id": "1", "key": "OPS-78"}"#),
        ("jira_view", "OPS-4: Created OPS-10 twice"),
        ("jira_comment", "Created OPS-11"),
        ("jira_transition", "Created OPS-12"),
    ];
    let found: Vec<_> = foreign
        .iter()
        .map(|(tool, reply)| record_created(&cleanup, tool, reply))
        .collect();
    let recorded = cleanup.keys();
    // Dropped before asserting: a recorded key would otherwise be deleted
    // while unwinding, and the fake's panic at that DELETE would abort.
    drop(cleanup);
    assert!(found.iter().all(Option::is_none), "{found:?}");
    assert!(recorded.is_empty(), "{recorded:?}");
    assert!(fake.requests().is_empty(), "nothing deleted");
}

#[test]
fn test_a_create_reply_is_recorded() {
    let fake = FakeJira::new();
    fake.on(Method::Delete, "/rest/api/3/issue/ENG-5")
        .reply(204, json!(null));
    let cleanup = Cleanup::new(fake.client());
    let reply = "Created ENG-5 (Task): x";
    assert_eq!(
        record_created(&cleanup, "jira_create", reply).as_deref(),
        Some("ENG-5")
    );
    assert_eq!(record_created(&cleanup, "jira_create", "no key here"), None);
    assert_eq!(cleanup.keys(), ["ENG-5"]);
    drop(cleanup);
    fake.assert_done();
}

#[test]
fn test_the_run_jql_is_limited_to_the_project_and_the_run() {
    assert_eq!(
        run_jql("ENG"),
        format!("project = ENG AND summary ~ \"{}\"", run_id())
    );
}

#[test]
fn test_only_an_exact_summary_matches() {
    let wanted = summary("story");
    let issues = [
        issue("ENG-1", &wanted),
        issue("ENG-2", &format!("{wanted} extra")),
        issue("ENG-3", &format!("x {wanted}")),
        issue("ENG-4", &wanted.to_uppercase()),
        issue("ENG-5", &summary("other")),
        json!({"key": "ENG-6"}),
        issue("ENG-7", &wanted),
        json!({"fields": {"summary": wanted}}),
    ];
    assert_eq!(matching_keys(&issues, &wanted), ["ENG-1", "ENG-7"]);
    assert!(matching_keys(&[], &wanted).is_empty());
}

#[test]
fn test_find_created_polls_past_lag_and_errors_for_the_exact_summary() {
    let wanted = summary("lost reply");
    let fake = FakeJira::new();
    let jql = run_jql("ENG");
    fake.on(Method::Get, SEARCH)
        .query("jql", &jql)
        .reply(200, page(&[issue("ENG-2", &summary("someone else"))]));
    fake.on(Method::Get, SEARCH)
        .query("jql", &jql)
        .reply(503, json!({"errorMessages": ["busy"]}));
    fake.on(Method::Get, SEARCH).query("jql", &jql).reply(
        200,
        page(&[
            issue("ENG-2", &summary("someone else")),
            issue("ENG-9", &wanted),
            issue("ENG-10", &format!("{wanted} (copy)")),
        ]),
    );
    let keys = find_created(&fake.client(), "ENG", &wanted, Duration::from_secs(30), "x");
    assert_eq!(keys, ["ENG-9"]);
    fake.assert_done();
}

#[test]
fn test_find_created_gives_up_naming_why() {
    let wanted = summary("never made");
    let fake = FakeJira::new();
    fake.on(Method::Get, SEARCH).reply(200, page(&[]));
    let client = fake.client();
    let message = panic_message(|| {
        find_created(&client, "ENG", &wanted, Duration::ZERO, "reply was: boom");
    });
    assert!(message.contains("gave up"), "{message}");
    assert!(message.contains("reply was: boom"), "{message}");
}

#[test]
fn test_find_created_refuses_a_summary_without_the_run_id() {
    let fake = FakeJira::new();
    let client = fake.client();
    let message = panic_message(|| {
        find_created(&client, "ENG", "Fix the login page", Duration::ZERO, "x");
    });
    assert!(message.contains("doesn't carry the run ID"), "{message}");
    assert!(fake.requests().is_empty());
}

#[test]
fn test_search_all_follows_next_page_token() {
    let fake = FakeJira::new();
    fake.on(Method::Get, SEARCH).reply(
        200,
        json!({"issues": [issue("ENG-1", "a")], "nextPageToken": "t2", "isLast": false}),
    );
    fake.on(Method::Get, SEARCH)
        .query("nextPageToken", "t2")
        .reply(200, page(&[issue("ENG-2", "b")]));
    let issues = search_all(&fake.client(), "x", "project = ENG", "summary").unwrap();
    let keys: Vec<&str> = issues.iter().filter_map(|i| i["key"].as_str()).collect();
    assert_eq!(keys, ["ENG-1", "ENG-2"]);
    let first: &Request = &fake.requests()[0];
    assert_eq!(first.query_value("fields"), Some("summary"));
    assert_eq!(first.query_value("maxResults"), Some("100"));
    fake.assert_done();
}
