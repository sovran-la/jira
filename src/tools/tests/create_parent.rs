//! `jira_create` with `parent` and a type that isn't a sub-task type (a
//! Story under an Epic, say): sent as given, confirmed by the read-back, and
//! Jira's refusal of the pairing reported. Also the project-level sub-task
//! errors when `type` is left out.

use super::create::{create_request, parent_readback, types, types_path, types_request};
use super::{SITE, call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use serde_json::{Value, json};

/// The shared types plus a Story and an Epic.
fn types_with_story() -> Value {
    let mut types = types();
    let list = types["issueTypes"].as_array_mut().unwrap();
    list.push(json!({"id": "10004", "name": "Story", "subtask": false}));
    list.push(json!({"id": "10000", "name": "Epic", "subtask": false}));
    types
}

/// A project's types with no sub-task type.
fn types_without_subtasks() -> Value {
    json!({"issueTypes": [
        {"id": "10001", "name": "Task", "subtask": false},
        {"id": "10004", "name": "Story", "subtask": false},
    ]})
}

fn read_back(key: &str) -> Request {
    Request::get(format!("/rest/api/3/issue/{key}")).query("fields", "parent")
}

#[test]
fn test_story_with_a_parent_is_sent_with_the_parent_and_confirmed() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG"))
        .reply(200, types_with_story());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14")
        .reply(200, parent_readback("ENG-14", Some("ENG-1")));
    let reply = ok(call(
        "jira_create",
        json!({"summary": "Login page", "type": "story", "parent": "ENG-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [
            types_request("ENG"),
            create_request(json!({
                "project": {"key": "ENG"},
                "summary": "Login page",
                "issuetype": {"id": "10004"},
                "parent": {"key": "ENG-1"},
            })),
            read_back("ENG-14"),
        ]
    );
    assert_eq!(
        reply,
        format!("Created ENG-14 (Story) under ENG-1: Login page\n{SITE}/browse/ENG-14")
    );
    fake.assert_done();
}

#[test]
fn test_task_with_a_parent_is_sent_with_the_parent_and_confirmed() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-15"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-15")
        .reply(200, parent_readback("ENG-15", Some("ENG-1")));
    let reply = ok(call(
        "jira_create",
        json!({"summary": "Wire it", "type": " Task ", "parent": "ENG-1"}),
        &ready(&fake),
    ));
    let body = fake.requests()[1].body.clone().unwrap();
    assert_eq!(body["fields"]["issuetype"], json!({"id": "10001"}));
    assert_eq!(body["fields"]["parent"], json!({"key": "ENG-1"}));
    assert_eq!(fake.requests()[2], read_back("ENG-15"));
    assert_eq!(
        reply,
        format!("Created ENG-15 (Task) under ENG-1: Wire it\n{SITE}/browse/ENG-15")
    );
    fake.assert_done();
}

#[test]
fn test_named_type_with_a_parent_works_in_a_project_without_subtask_types() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("OPS"))
        .reply(200, types_without_subtasks());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "OPS-3"}));
    fake.on(Method::Get, "/rest/api/3/issue/OPS-3")
        .reply(200, parent_readback("OPS-3", Some("OPS-1")));
    let reply = ok(call(
        "jira_create",
        json!({"summary": "x", "type": "Story", "project": "OPS", "parent": "OPS-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests()[1].body.as_ref().unwrap()["fields"]["issuetype"],
        json!({"id": "10004"})
    );
    assert!(
        reply.starts_with("Created OPS-3 (Story) under OPS-1: x"),
        "{reply}"
    );
    fake.assert_done();
}

#[test]
fn test_jira_refusing_the_parent_and_type_pairing_is_reported_with_context() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG"))
        .reply(200, types_with_story());
    fake.on(Method::Post, "/rest/api/3/issue").reply(
        400,
        json!({
            "errorMessages": [],
            "errors": {"parent": "Given parent work item does not belong to appropriate hierarchy."}
        }),
    );
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "type": "Story", "parent": "ENG-2"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "creating the issue in ENG: Jira returned 400: parent: Given parent work item does \
         not belong to appropriate hierarchy."
    );
    // The create carried the pairing, and nothing was read back.
    assert_eq!(fake.requests().len(), 2);
    let body = fake.requests()[1].body.clone().unwrap();
    assert_eq!(body["fields"]["issuetype"], json!({"id": "10004"}));
    assert_eq!(body["fields"]["parent"], json!({"key": "ENG-2"}));
    fake.assert_done();
}

#[test]
fn test_story_read_back_with_another_parent_is_a_failure() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG"))
        .reply(200, types_with_story());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14")
        .reply(200, parent_readback("ENG-14", Some("ENG-9")));
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "type": "Story", "parent": "ENG-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "Created ENG-14, but Jira shows its parent as ENG-9 instead of ENG-1. Check ENG-14 \
         before relying on it."
    );
    fake.assert_done();
}

#[test]
fn test_story_read_back_without_a_parent_is_a_failure() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG"))
        .reply(200, types_with_story());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14")
        .reply(200, parent_readback("ENG-14", None));
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "type": "Story", "parent": "ENG-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "Created ENG-14, but Jira shows no parent on it, not ENG-1. Check ENG-14 before \
         relying on it."
    );
    fake.assert_done();
}

#[test]
fn test_parent_without_type_in_a_project_without_subtask_types_creates_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("OPS"))
        .reply(200, types_without_subtasks());
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "project": "OPS", "parent": "OPS-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "OPS has no sub-task issue type, so `parent` without `type` can't make a sub-task \
         there; pass `type` for another kind of child (e.g. a Story under an Epic). Issue \
         types in OPS: Task, Story"
    );
    assert_eq!(fake.requests(), [types_request("OPS")]);
}

#[test]
fn test_parent_without_type_among_several_subtask_types_creates_nothing() {
    let fake = FakeJira::new();
    let mut several = types();
    several["issueTypes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "10005", "name": "Chore", "subtask": true}));
    fake.on(Method::Get, &types_path("ENG")).reply(200, several);
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "parent": "ENG-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "ENG has more than one sub-task issue type; pass `type` as one of: Sub-Task, Chore"
    );
    assert_eq!(fake.requests(), [types_request("ENG")]);
}
