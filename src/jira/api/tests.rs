//! The typed calls `install` and `health` make: the request each one sends,
//! and what it reads back.

use crate::jira::fake::FakeJira;
use crate::jira::{ErrorKind, Method, Request, TransportError};
use serde_json::json;

#[test]
fn test_server_info_reads_cloud() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/serverInfo").reply(
        200,
        json!({
            "baseUrl": "https://acme.atlassian.net",
            "deploymentType": "Cloud",
            "version": "1001.0.0-SNAPSHOT",
            "serverTitle": "Jira",
            "buildNumber": 100_000
        }),
    );
    let info = fake.client().server_info().unwrap();
    assert!(info.is_cloud());
    assert_eq!(info.base_url.as_deref(), Some("https://acme.atlassian.net"));
    assert_eq!(
        fake.requests(),
        vec![Request::get("/rest/api/3/serverInfo")]
    );
}

#[test]
fn test_server_info_reads_data_center_and_missing_type() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .reply(200, json!({"deploymentType": "Server"}));
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .reply(200, json!({}));
    assert!(!fake.client().server_info().unwrap().is_cloud());
    assert!(!fake.client().server_info().unwrap().is_cloud());
}

#[test]
fn test_server_info_unreachable_says_what_was_attempted() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .fail(TransportError::Connect("host not found".into()));
    let err = fake.client().server_info().unwrap_err();
    assert!(matches!(err.kind, ErrorKind::Unreachable(_)));
    assert_eq!(err.action, "checking the Jira site");
}

#[test]
fn test_myself_reads_the_user() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself").reply(
        200,
        json!({
            "accountId": "5b10ac8d82e05b22cc7d4ef5",
            "displayName": "Ada Lovelace",
            "emailAddress": "you@acme.com",
            "active": true,
            "timeZone": "America/Los_Angeles"
        }),
    );
    let me = fake.client().myself().unwrap();
    assert_eq!(me.account_id, "5b10ac8d82e05b22cc7d4ef5");
    assert_eq!(me.display_name, "Ada Lovelace");
    assert_eq!(me.email_address.as_deref(), Some("you@acme.com"));
    assert_eq!(me.active, Some(true));
}

#[test]
fn test_myself_with_a_hidden_email() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(200, json!({"accountId": "a1", "displayName": "Ada"}));
    assert_eq!(fake.client().myself().unwrap().email_address, None);
}

#[test]
fn test_myself_401() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(401, json!({}));
    let err = fake.client().myself().unwrap_err();
    assert_eq!(err.kind, ErrorKind::Unauthorized);
    assert_eq!(err.action, "checking who the API token belongs to");
}

#[test]
fn test_search_projects_sends_the_query_and_reads_the_page() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .query("query", "Platform Team")
        .reply(
            200,
            json!({
                "isLast": true, "total": 2, "startAt": 0, "maxResults": 50,
                "values": [
                    {"id": "10000", "key": "ENG", "name": "Engineering", "self": "x"},
                    {"id": "10001", "key": "OPS", "name": "Platform Team Ops"}
                ]
            }),
        );
    let page = fake.client().search_projects("Platform Team").unwrap();
    assert_eq!(page.values.len(), 2);
    assert_eq!(page.values[0].key, "ENG");
    assert_eq!(page.values[1].name, "Platform Team Ops");
    assert_eq!((page.is_last, page.total), (Some(true), Some(2)));
    assert_eq!(
        fake.requests(),
        vec![Request::get("/rest/api/3/project/search").query("query", "Platform Team")]
    );
}

#[test]
fn test_search_projects_with_no_matches() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .reply(200, json!({"isLast": true, "total": 0}));
    let page = fake.client().search_projects("nothing").unwrap();
    assert!(page.values.is_empty());
}

#[test]
fn test_search_projects_error_names_the_query() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .reply(500, json!({}));
    let err = fake.client().search_projects("ENG").unwrap_err();
    assert_eq!(err.action, "looking up project \"ENG\"");
}

#[test]
fn test_project_by_key_sends_the_key_uppercased_and_reads_the_match() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .query("keys", "OPS")
        .reply(
            200,
            json!({
                "isLast": true, "total": 1, "startAt": 0, "maxResults": 50,
                "values": [{"id": "10001", "key": "OPS", "name": "Operations"}]
            }),
        );
    let project = fake.client().project_by_key("ops").unwrap().unwrap();
    assert_eq!(
        (
            project.id.as_str(),
            project.key.as_str(),
            project.name.as_str()
        ),
        ("10001", "OPS", "Operations")
    );
    assert_eq!(
        fake.requests(),
        vec![Request::get("/rest/api/3/project/search").query("keys", "OPS")]
    );
}

#[test]
fn test_project_by_key_with_no_such_key_is_none() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .reply(200, json!({"isLast": true, "total": 0, "values": []}));
    fake.on(Method::Get, "/rest/api/3/project/search")
        .reply(200, json!({}));
    assert_eq!(fake.client().project_by_key("Platform Team").unwrap(), None);
    assert_eq!(fake.client().project_by_key("NOPE").unwrap(), None);
    assert_eq!(
        fake.requests()[0].query,
        [("keys".to_string(), "PLATFORM TEAM".to_string())]
    );
}

#[test]
fn test_project_by_key_ignores_any_other_project_returned() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search").reply(
        200,
        json!({"values": [{"id": "1", "key": "ENGX", "name": "Engine X"}]}),
    );
    assert_eq!(fake.client().project_by_key("ENG").unwrap(), None);
}

#[test]
fn test_project_by_key_error_names_the_key() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .reply(500, json!({"errorMessages": ["boom"]}));
    let err = fake.client().project_by_key("eng").unwrap_err();
    assert_eq!(err.action, "looking up project key \"ENG\"");
    assert_eq!(
        err.to_string(),
        "looking up project key \"ENG\": Jira returned 500: boom"
    );
}

#[test]
fn test_my_permissions_sends_both_keys_and_reads_them() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/mypermissions").reply(
        200,
        json!({"permissions": {
            "BROWSE_PROJECTS": {"id": "10", "key": "BROWSE_PROJECTS", "havePermission": true},
            "CREATE_ISSUES": {"id": "11", "key": "CREATE_ISSUES", "havePermission": false}
        }}),
    );
    let perms = fake.client().my_permissions("ENG").unwrap();
    assert!(perms.can_browse());
    assert!(!perms.can_create_issues());
    assert!(!perms.has("ADMINISTER"), "an unreturned key is not held");
    assert_eq!(
        fake.requests(),
        vec![
            Request::get("/rest/api/3/mypermissions")
                .query("projectKey", "ENG")
                .query("permissions", "BROWSE_PROJECTS,CREATE_ISSUES")
        ]
    );
}

#[test]
fn test_my_permissions_with_an_empty_answer_holds_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/mypermissions")
        .reply(200, json!({}));
    let perms = fake.client().my_permissions("OPS").unwrap();
    assert!(!perms.can_browse());
    assert!(!perms.can_create_issues());
}

#[test]
fn test_my_permissions_404_for_an_unknown_project() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/mypermissions").reply(
        404,
        json!({"errorMessages": ["No project could be found with key 'NOPE'."]}),
    );
    let err = fake.client().my_permissions("NOPE").unwrap_err();
    assert!(matches!(err.kind, ErrorKind::NotFound { .. }));
    assert_eq!(
        err.to_string(),
        "checking your permissions in NOPE: No project could be found with key 'NOPE'."
    );
}
