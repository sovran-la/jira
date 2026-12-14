use super::{SITE, call, ok, ready};
use crate::adf::markdown_to_adf;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use serde_json::{Value, json};

pub(super) fn types_path(project: &str) -> String {
    format!("/rest/api/3/issue/createmeta/{project}/issuetypes")
}

pub(super) fn types() -> Value {
    json!({"issueTypes": [
        {"id": "10001", "name": "Task", "subtask": false},
        {"id": "10002", "name": "Bug", "subtask": false},
        {"id": "10003", "name": "Sub-Task", "subtask": true},
    ]})
}

pub(super) fn types_request(project: &str) -> Request {
    Request::get(types_path(project)).query("maxResults", "200")
}

pub(super) fn create_request(fields: Value) -> Request {
    Request::post("/rest/api/3/issue", json!({"fields": fields}))
}

#[test]
fn test_minimal_create_uses_the_default_project_and_task() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "1", "key": "ENG-13", "self": "x"}));
    let reply = ok(call(
        "jira_create",
        json!({"summary": " New thing "}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [
            types_request("ENG"),
            create_request(json!({
                "project": {"key": "ENG"},
                "summary": "New thing",
                "issuetype": {"id": "10001"},
            })),
        ]
    );
    assert_eq!(
        reply,
        format!("Created ENG-13 (Task): New thing\n{SITE}/browse/ENG-13")
    );
    fake.assert_done();
}

#[test]
fn test_every_field_is_sent() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("OPS")).reply(200, types());
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(200, json!({"accountId": "me-id", "displayName": "Me"}));
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "1", "key": "OPS-2"}));
    let reply = ok(call(
        "jira_create",
        json!({
            "summary": "Broken",
            "description": "See ENG-1 and **this**",
            "type": "bug",
            "project": "OPS",
            "assignee": "me",
            "labels": [" web ", "", "auth"],
        }),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [
            types_request("OPS"),
            Request::get("/rest/api/3/myself"),
            create_request(json!({
                "project": {"key": "OPS"},
                "summary": "Broken",
                "issuetype": {"id": "10002"},
                "description": markdown_to_adf("See ENG-1 and **this**", SITE, &super::config().projects),
                "assignee": {"accountId": "me-id"},
                "labels": ["web", "auth"],
            })),
        ]
    );
    assert_eq!(
        reply,
        format!("Created OPS-2 (Bug), assigned to Me: Broken\n{SITE}/browse/OPS-2")
    );
}

#[test]
fn test_issue_types_read_from_values_too() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG"))
        .reply(200, json!({"values": [{"id": "7", "name": "task"}]}));
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "1", "key": "ENG-1"}));
    ok(call("jira_create", json!({"summary": "x"}), &ready(&fake)));
    assert_eq!(
        fake.requests()[1].body.as_ref().unwrap()["fields"]["issuetype"],
        json!({"id": "7"})
    );
}

pub(super) fn parent_readback(key: &str, parent: Option<&str>) -> Value {
    json!({"key": key, "fields": {"parent": parent.map(|key| json!({"key": key}))}})
}

#[test]
fn test_parent_makes_a_subtask_and_confirms_it() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14")
        .reply(200, parent_readback("ENG-14", Some("ENG-1")));
    let reply = ok(call(
        "jira_create",
        json!({"summary": "Part", "parent": "eng-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [
            types_request("ENG"),
            create_request(json!({
                "project": {"key": "ENG"},
                "summary": "Part",
                "issuetype": {"id": "10003"},
                "parent": {"key": "eng-1"},
            })),
            Request::get("/rest/api/3/issue/ENG-14").query("fields", "parent"),
        ]
    );
    assert_eq!(
        reply,
        // The parent as Jira recorded it, not as typed.
        format!("Created ENG-14 (Sub-Task) under ENG-1: Part\n{SITE}/browse/ENG-14")
    );
}

#[test]
fn test_parent_with_an_explicit_subtask_type_in_another_case() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14")
        .reply(200, parent_readback("ENG-14", Some("ENG-1")));
    ok(call(
        "jira_create",
        json!({"summary": "Part", "parent": "ENG-1", "type": "Sub-task"}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests()[1].body.as_ref().unwrap()["fields"]["issuetype"],
        json!({"id": "10003"})
    );
}

#[test]
fn test_raw_returns_the_create_response_after_confirming() {
    let fake = FakeJira::new();
    let created = json!({"id": "2", "key": "ENG-14", "self": "https://x"});
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, created.clone());
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14")
        .reply(200, parent_readback("ENG-14", Some("ENG-1")));
    let reply = ok(call(
        "jira_create",
        json!({"summary": "Part", "parent": "ENG-1", "raw": true}),
        &ready(&fake),
    ));
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap(), created);
    fake.assert_done();
}
