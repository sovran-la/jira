//! `jira_create`'s priority, due date, components and fix versions,
//! resolved through the createmeta of the project and issue type.

use super::create::{create_request, types, types_path, types_request};
use super::{SITE, call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use serde_json::{Value, json};

const FIELDS_PATH: &str = "/rest/api/3/issue/createmeta/ENG/issuetypes/10002";

fn fields_request() -> Request {
    Request::get(FIELDS_PATH)
        .query("startAt", "0")
        .query("maxResults", "200")
}

fn createmeta() -> Value {
    json!({"startAt": 0, "total": 4, "fields": [
        {"fieldId": "priority", "allowedValues": [{"id": "2", "name": "High"}, {"id": "3", "name": "Medium"}]},
        {"fieldId": "duedate"},
        {"fieldId": "components", "allowedValues": [{"id": "10", "name": "UI"}]},
        {"fieldId": "fixVersions", "allowedValues": [{"id": "20", "name": "1.0"}]}
    ]})
}

#[test]
fn test_every_new_field_is_resolved_for_the_type_being_created() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Get, FIELDS_PATH).reply(200, createmeta());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "1", "key": "ENG-9"}));
    let reply = ok(call(
        "jira_create",
        json!({"summary": "S", "type": "bug", "priority": "medium", "due_date": "2027-01-15",
               "components": ["ui"], "fix_versions": ["1.0"]}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [
            types_request("ENG"),
            fields_request(),
            create_request(json!({
                "project": {"key": "ENG"},
                "summary": "S",
                "issuetype": {"id": "10002"},
                "priority": {"id": "3"},
                "duedate": "2027-01-15",
                "components": [{"id": "10"}],
                "fixVersions": [{"id": "20"}],
            })),
        ]
    );
    assert_eq!(
        reply,
        format!(
            "Created ENG-9 (Bug), with priority (Medium), due date (2027-01-15), \
             components (UI), fix versions (1.0): S\n{SITE}/browse/ENG-9"
        )
    );
}

#[test]
fn test_empty_lists_on_create_set_nothing_and_fetch_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "1", "key": "ENG-9"}));
    let reply = ok(call(
        "jira_create",
        json!({"summary": "S", "components": [], "fix_versions": []}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [
            types_request("ENG"),
            create_request(json!({
                "project": {"key": "ENG"},
                "summary": "S",
                "issuetype": {"id": "10001"},
            })),
        ]
    );
    assert_eq!(
        reply,
        format!("Created ENG-9 (Task): S\n{SITE}/browse/ENG-9")
    );
}

#[test]
fn test_an_empty_list_beside_another_field_sends_nothing_for_that_list() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Get, FIELDS_PATH).reply(
        200,
        json!({"total": 1, "fields": [
            {"fieldId": "priority", "allowedValues": [{"id": "2", "name": "High"}]}
        ]}),
    );
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "1", "key": "ENG-9"}));
    let reply = ok(call(
        "jira_create",
        json!({"summary": "S", "type": "Bug", "priority": "High", "components": [],
               "fix_versions": []}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [
            types_request("ENG"),
            fields_request(),
            create_request(json!({
                "project": {"key": "ENG"},
                "summary": "S",
                "issuetype": {"id": "10002"},
                "priority": {"id": "2"},
            })),
        ]
    );
    assert_eq!(
        reply,
        format!("Created ENG-9 (Bug), with priority (High): S\n{SITE}/browse/ENG-9")
    );
}

#[test]
fn test_a_field_the_type_does_not_have_says_the_project_does_not_use_it() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Get, FIELDS_PATH)
        .reply(200, json!({"total": 1, "fields": [{"fieldId": "summary"}]}));
    let message = err(call(
        "jira_create",
        json!({"summary": "S", "type": "Bug", "fix_versions": ["1.0"]}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "a new Bug in ENG has no fix versions field: Jira doesn't list one for it, so its \
         project doesn't use fix versions"
    );
    assert_eq!(fake.requests().len(), 2, "no create was sent");
}

#[test]
fn test_an_unknown_priority_lists_the_allowed_ones_and_creates_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Get, FIELDS_PATH).reply(200, createmeta());
    let message = err(call(
        "jira_create",
        json!({"summary": "S", "type": "Bug", "priority": "Blocker"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "no priority is named \"Blocker\" for a new Bug in ENG. The values allowed are:\n\
         - High\n- Medium"
    );
    assert_eq!(fake.requests().len(), 2);
}

#[test]
fn test_due_date_none_or_a_bad_date_is_refused_before_any_request() {
    for (bad, expected) in [
        (
            "none",
            "`due_date` can't be `none` on a new issue; leave it out instead",
        ),
        (
            "2027-02-30",
            "`due_date` must be a date written YYYY-MM-DD, like 2027-01-15; got \"2027-02-30\"",
        ),
    ] {
        let fake = FakeJira::new();
        let message = err(call(
            "jira_create",
            json!({"summary": "S", "due_date": bad}),
            &ready(&fake),
        ));
        assert!(message.starts_with(expected), "{message}");
        assert!(!message.contains("clear"), "{message}");
        assert_eq!(fake.requests(), []);
    }
}
