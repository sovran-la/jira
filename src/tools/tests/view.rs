use super::{call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use crate::tools::view::VIEW_FIELDS;
use serde_json::{Value, json};

fn doc(text: &str) -> Value {
    json!({"type": "doc", "version": 1, "content": [
        {"type": "paragraph", "content": [{"type": "text", "text": text}]}
    ]})
}

fn full_issue() -> Value {
    json!({
        "key": "ENG-1",
        "fields": {
            "summary": "Fix login",
            "issuetype": {"name": "Bug"},
            "status": {"name": "In Progress"},
            "priority": {"name": "High"},
            "assignee": {"accountId": "a", "displayName": "Ada"},
            "reporter": {"accountId": "b", "displayName": "Bob"},
            "parent": {"key": "ENG-0", "fields": {"summary": "Auth epic"}},
            "labels": ["auth", "web"],
            "issuelinks": [
                {"type": {"name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
                 "outwardIssue": {"key": "ENG-2", "fields": {"summary": "Ship it"}}},
                {"type": {"name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
                 "inwardIssue": {"key": "OPS-3"}}
            ],
            "description": doc("The form breaks."),
        }
    })
}

fn comment(id: &str, who: &str, when: &str, text: &str) -> Value {
    json!({"id": id, "author": {"accountId": id, "displayName": who}, "created": when, "body": doc(text)})
}

fn issue_request() -> Request {
    Request::get("/rest/api/3/issue/ENG-1").query("fields", VIEW_FIELDS)
}

fn comments_request(n: &str) -> Request {
    Request::get("/rest/api/3/issue/ENG-1/comment")
        .query("orderBy", "-created")
        .query("startAt", "0")
        .query("maxResults", n)
}

#[test]
fn test_default_view_shows_header_description_and_last_five_comments_oldest_first() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, full_issue());
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1/comment")
        .reply(
            200,
            json!({"total": 7, "comments": [
                comment("2", "Bob", "2026-12-02T09:30:00.000+0000", "Newer"),
                comment("1", "Ada", "2026-12-01T10:00:00.000+0000", "Older"),
            ]}),
        );
    let reply = ok(call("jira_view", json!({"key": "ENG-1"}), &ready(&fake)));
    assert_eq!(fake.requests(), [issue_request(), comments_request("5")]);
    assert_eq!(
        reply,
        "ENG-1: Fix login\n\
         Type: Bug | Status: In Progress | Priority: High\n\
         Assignee: Ada | Reporter: Bob\n\
         Parent: ENG-0 Auth epic\n\
         Labels: auth, web\n\
         Links:\n\
         - blocks ENG-2 Ship it\n\
         - is blocked by OPS-3\n\
         URL: https://acme.atlassian.net/browse/ENG-1\n\
         \n\
         Description:\n\
         The form breaks.\n\
         \n\
         Comments (latest 2 of 7, oldest first):\n\
         \n\
         Ada, 2026-12-01 10:00:\n\
         Older\n\
         \n\
         Bob, 2026-12-02 09:30:\n\
         Newer"
    );
}

#[test]
fn test_zero_comments_skips_the_comment_request() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, json!({"key": "ENG-1", "fields": {"summary": "Bare"}}));
    let reply = ok(call(
        "jira_view",
        json!({"key": "ENG-1", "comments": 0}),
        &ready(&fake),
    ));
    assert_eq!(fake.requests(), [issue_request()]);
    assert_eq!(
        reply,
        "ENG-1: Bare\n\
         Type: - | Status: - | Priority: -\n\
         Assignee: Unassigned | Reporter: -\n\
         Parent: none\n\
         Labels: none\n\
         Links: none\n\
         URL: https://acme.atlassian.net/browse/ENG-1\n\
         \n\
         Description:\n\
         (none)"
    );
}

#[test]
fn test_comment_count_is_sent_and_bounded() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, json!({"key": "ENG-1"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1/comment")
        .reply(200, json!({"total": 0, "comments": []}));
    let reply = ok(call(
        "jira_view",
        json!({"key": "ENG-1", "comments": 100}),
        &ready(&fake),
    ));
    assert_eq!(fake.requests()[1], comments_request("100"));
    assert!(reply.ends_with("Comments: none"), "{reply}");

    let fake = FakeJira::new();
    let message = err(call(
        "jira_view",
        json!({"key": "ENG-1", "comments": 101}),
        &ready(&fake),
    ));
    assert_eq!(message, "`comments` must be from 0 to 100, got 101");
    assert!(fake.requests().is_empty());
}

#[test]
fn test_all_comments_shown_says_how_many() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, json!({"key": "ENG-1"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1/comment")
        .reply(
            200,
            json!({"total": 1, "comments": [{"id": "1", "body": doc("Hi")}]}),
        );
    let reply = ok(call("jira_view", json!({"key": "ENG-1"}), &ready(&fake)));
    assert!(
        reply.ends_with("Comments (1, oldest first):\n\nUnknown:\nHi"),
        "{reply}"
    );
}

#[test]
fn test_raw_returns_the_issue_and_comments_json() {
    let fake = FakeJira::new();
    let comments = json!({"total": 0, "comments": []});
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, full_issue());
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1/comment")
        .reply(200, comments.clone());
    let reply = ok(call(
        "jira_view",
        json!({"key": "ENG-1", "raw": true}),
        &ready(&fake),
    ));
    let value: Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(value, json!({"issue": full_issue(), "comments": comments}));

    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, full_issue());
    let reply = ok(call(
        "jira_view",
        json!({"key": "ENG-1", "raw": true, "comments": 0}),
        &ready(&fake),
    ));
    let value: Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(value, json!({"issue": full_issue(), "comments": null}));
}

#[test]
fn test_comment_failure_is_reported_under_its_own_action() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, full_issue());
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1/comment")
        .reply(500, json!({}));
    let message = err(call("jira_view", json!({"key": "ENG-1"}), &ready(&fake)));
    assert_eq!(
        message,
        "reading ENG-1's comments: Jira returned 500 with no error message"
    );
}
