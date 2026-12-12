use super::{call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use serde_json::{Value, json};

const PATH: &str = "/rest/api/3/search/jql";

fn issue(key: &str, assignee: Option<&str>) -> Value {
    json!({
        "key": key,
        "fields": {
            "summary": format!("Summary of {key}"),
            "issuetype": {"name": "Bug"},
            "status": {"name": "In Progress"},
            "assignee": assignee.map(|name| json!({"accountId": "a", "displayName": name})),
        }
    })
}

fn expected(jql: &str, limit: &str, fields: &str) -> Request {
    Request::get(PATH)
        .query("jql", jql)
        .query("maxResults", limit)
        .query("fields", fields)
}

#[test]
fn test_defaults_ask_for_twenty_and_only_the_line_fields() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(
        200,
        json!({"issues": [issue("ENG-1", Some("Ada")), issue("ENG-2", None)], "isLast": true}),
    );
    let reply = ok(call(
        "jira_search",
        json!({"jql": " project = ENG "}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [expected(
            "project = ENG",
            "20",
            "summary,issuetype,status,assignee"
        )]
    );
    assert_eq!(
        reply,
        "ENG-1 | Bug | In Progress | Ada | Summary of ENG-1\n\
         ENG-2 | Bug | In Progress | Unassigned | Summary of ENG-2"
    );
}

#[test]
fn test_limit_is_sent_and_bounded() {
    for limit in [1, 100] {
        let fake = FakeJira::new();
        fake.on(Method::Get, PATH).reply(200, json!({"issues": []}));
        ok(call(
            "jira_search",
            json!({"jql": "x", "limit": limit}),
            &ready(&fake),
        ));
        assert_eq!(
            fake.requests()[0].query_value("maxResults"),
            Some(&*limit.to_string())
        );
    }
    for limit in [0, 101] {
        let fake = FakeJira::new();
        let message = err(call(
            "jira_search",
            json!({"jql": "x", "limit": limit}),
            &ready(&fake),
        ));
        assert_eq!(
            message,
            format!("`limit` must be from 1 to 100, got {limit}")
        );
        assert!(fake.requests().is_empty());
    }
}

#[test]
fn test_more_results_are_announced() {
    for page in [
        json!({"issues": [issue("ENG-1", None)], "isLast": false, "nextPageToken": "t"}),
        json!({"issues": [issue("ENG-1", None)], "nextPageToken": "t"}),
    ] {
        let fake = FakeJira::new();
        fake.on(Method::Get, PATH).reply(200, page);
        let reply = ok(call(
            "jira_search",
            json!({"jql": "x", "limit": 1}),
            &ready(&fake),
        ));
        assert!(
            reply.ends_with(
                "More issues match than the 1 shown; narrow the JQL or raise `limit` (max 100)."
            ),
            "{reply}"
        );
    }
}

#[test]
fn test_no_matches_says_so() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH)
        .reply(200, json!({"issues": [], "isLast": true}));
    assert_eq!(
        ok(call("jira_search", json!({"jql": "x"}), &ready(&fake))),
        "No issues match that JQL."
    );
}

#[test]
fn test_extra_fields_are_requested_and_shown_under_each_issue() {
    let fake = FakeJira::new();
    let mut first = issue("ENG-1", None);
    first["fields"]["priority"] = json!({"name": "High"});
    first["fields"]["labels"] = json!(["a", "b"]);
    first["fields"]["customfield_10016"] = json!(5);
    fake.on(Method::Get, PATH)
        .reply(200, json!({"issues": [first], "isLast": true}));
    let reply = ok(call(
        "jira_search",
        json!({"jql": "x", "fields": ["priority", "labels,customfield_10016", "summary", "priority", " ", "duedate"]}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests()[0].query_value("fields"),
        Some("summary,issuetype,status,assignee,priority,labels,customfield_10016,duedate")
    );
    assert_eq!(
        reply,
        "ENG-1 | Bug | In Progress | Unassigned | Summary of ENG-1\n  \
         priority: High; labels: a, b; customfield_10016: 5; duedate: -"
    );
}

#[test]
fn test_raw_returns_jiras_json() {
    let fake = FakeJira::new();
    let body = json!({"issues": [issue("ENG-1", None)], "isLast": true});
    fake.on(Method::Get, PATH).reply(200, body.clone());
    let reply = ok(call(
        "jira_search",
        json!({"jql": "x", "raw": true}),
        &ready(&fake),
    ));
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap(), body);
}

#[test]
fn test_raw_false_and_null_options_are_the_defaults() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(200, json!({"issues": []}));
    let reply = ok(call(
        "jira_search",
        json!({"jql": "x", "raw": false, "limit": null, "fields": null}),
        &ready(&fake),
    ));
    assert_eq!(reply, "No issues match that JQL.");
    assert_eq!(fake.requests()[0].query_value("maxResults"), Some("20"));
}
