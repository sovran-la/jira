//! `jira_create`'s refusals and its read-back failures.

use super::create::{types, types_path};
use super::{call, err, ok, ready};
use crate::jira::Method;
use crate::jira::fake::FakeJira;
use serde_json::json;

#[test]
fn test_unknown_type_lists_the_projects_types_and_creates_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "type": "Story"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "ENG has no issue type named \"Story\". Issue types in ENG: Task, Bug, Sub-Task"
    );
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_parent_with_a_non_subtask_type_is_refused() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "type": "Task", "parent": "ENG-1"}),
        &ready(&fake),
    ));
    assert!(
        message.contains("\"Task\" isn't a sub-task type"),
        "{message}"
    );
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_subtask_type_without_parent_is_refused() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "type": "sub-task"}),
        &ready(&fake),
    ));
    assert!(message.contains("needs `parent`"), "{message}");
}

#[test]
fn test_parent_mismatch_is_reported_not_accepted() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14").reply(
        200,
        json!({"key": "ENG-14", "fields": {"parent": {"key": "ENG-9"}}}),
    );
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "parent": "ENG-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "Created ENG-14, but Jira shows its parent as ENG-9 instead of ENG-1. Check ENG-14 \
         before relying on it."
    );
}

#[test]
fn test_missing_parent_on_read_back_is_reported() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14")
        .reply(200, json!({"key": "ENG-14", "fields": {}}));
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "parent": "ENG-1"}),
        &ready(&fake),
    ));
    assert!(
        message.contains("Jira shows no parent on it, not ENG-1"),
        "{message}"
    );
}

#[test]
fn test_read_back_failure_is_reported_under_its_action() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14")
        .reply(404, json!({}));
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "parent": "ENG-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "reading back ENG-14 to confirm its parent: Jira says it doesn't exist (404)"
    );
}

#[test]
fn test_create_reply_without_a_key_is_an_error() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2"}));
    let message = err(call("jira_create", json!({"summary": "x"}), &ready(&fake)));
    assert_eq!(
        message,
        "creating the issue in ENG: Jira's reply had no issue key"
    );
}

#[test]
fn test_unresolved_assignee_creates_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Get, "/rest/api/3/user/search")
        .reply(200, json!([]));
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "assignee": "ghost"}),
        &ready(&fake),
    ));
    assert!(
        message.contains("no Jira user matches \"ghost\""),
        "{message}"
    );
    assert!(fake.requests().iter().all(|r| r.method == Method::Get));
}

#[test]
fn test_account_id_assignee_is_sent_without_a_lookup() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-3"}));
    ok(call(
        "jira_create",
        json!({"summary": "x", "assignee": "5b10ac8d82e05b22cc7d4ef5"}),
        &ready(&fake),
    ));
    assert_eq!(fake.requests().len(), 2);
    assert_eq!(
        fake.requests()[1].body.as_ref().unwrap()["fields"]["assignee"],
        json!({"accountId": "5b10ac8d82e05b22cc7d4ef5"})
    );
}
