//! Priority, component and version names against editmeta and createmeta.

use super::super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{ErrorKind, Method, Request};
use serde_json::json;

const PRIORITY: Label = Label {
    one: "priority",
    field: "priority",
};
const COMPONENTS: Label = Label {
    one: "component",
    field: "components",
};
const FIX_VERSIONS: Label = Label {
    one: "fix version",
    field: "fix versions",
};

const PRIORITIES: &[(&str, &str)] = &[("1", "Highest"), ("2", "High"), ("3", "Medium")];

fn meta() -> FieldMeta {
    FieldMeta::new(
        "ENG-1",
        &[
            ("priority", PRIORITIES),
            ("components", &[("10", "UI"), ("11", "API")]),
            ("fixVersions", &[]),
            ("duedate", &[]),
        ],
    )
}

fn unresolved(result: Result<impl std::fmt::Debug, ResolveError>) -> String {
    match result {
        Err(ResolveError::Unresolved(message)) => message,
        other => panic!("expected Unresolved, got {other:?}"),
    }
}

#[test]
fn test_exact_and_case_insensitive_matches() {
    let meta = meta();
    for name in ["High", "high", "HIGH", "  high "] {
        let found = meta.one("priority", PRIORITY, name).unwrap();
        assert_eq!((found.id.as_str(), found.name.as_str()), ("2", "High"));
    }
}

#[test]
fn test_a_prefix_is_not_a_match() {
    let message = unresolved(meta().one("priority", PRIORITY, "Hi"));
    assert_eq!(
        message,
        "no priority is named \"Hi\" for ENG-1. The values allowed are:\n- Highest\n- High\n- Medium"
    );
}

#[test]
fn test_several_matches_list_them_with_their_ids() {
    let meta = FieldMeta::new(
        "ENG-1",
        &[("fixVersions", &[("1", "Beta"), ("2", "beta"), ("3", "1.0")])],
    );
    let message = unresolved(meta.one("fixVersions", FIX_VERSIONS, "BETA"));
    assert_eq!(
        message,
        "\"BETA\" matches more than one fix version for ENG-1; rename one in Jira to \
         tell them apart:\n- Beta (ID 1)\n- beta (ID 2)"
    );
}

#[test]
fn test_a_field_missing_from_the_metadata_says_the_project_does_not_use_it() {
    let meta = FieldMeta::new("a new Task in ENG", &[("priority", PRIORITIES)]);
    let message = unresolved(meta.many("components", COMPONENTS, &["UI".into()]));
    assert_eq!(
        message,
        "a new Task in ENG has no components field: Jira doesn't list one for it, \
         so its project doesn't use components"
    );
    assert!(!message.contains("is named"));
    assert!(meta.require("duedate", "due date").is_err());
    assert!(meta.require("priority", "priority").is_ok());
}

#[test]
fn test_a_field_with_no_values_says_so() {
    let message = unresolved(meta().one("fixVersions", FIX_VERSIONS, "1.0"));
    assert_eq!(
        message,
        "no fix version is named \"1.0\": Jira offers no fix version values for ENG-1"
    );
}

#[test]
fn test_many_keeps_order_and_drops_repeats() {
    let names: Vec<String> = ["api", "UI", "API"].map(String::from).to_vec();
    let found = meta().many("components", COMPONENTS, &names).unwrap();
    let ids: Vec<&str> = found.iter().map(|value| value.id.as_str()).collect();
    assert_eq!(ids, ["11", "10"]);
}

#[test]
fn test_many_with_an_empty_list_is_empty_but_the_field_must_exist() {
    assert_eq!(meta().many("components", COMPONENTS, &[]).unwrap(), []);
    let without = FieldMeta::new("ENG-1", &[]);
    assert!(unresolved(without.many("components", COMPONENTS, &[])).contains("doesn't use"));
}

#[test]
fn test_many_fails_on_the_first_unknown_name() {
    let names: Vec<String> = ["UI", "Backend"].map(String::from).to_vec();
    let message = unresolved(meta().many("components", COMPONENTS, &names));
    assert!(
        message.starts_with("no component is named \"Backend\""),
        "{message}"
    );
    assert!(message.ends_with("- UI\n- API"), "{message}");
}

#[test]
fn test_editmeta_reads_the_fields_object() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1/editmeta")
        .reply(
            200,
            json!({"fields": {
                "priority": {"name": "Priority", "allowedValues": [
                    {"id": "2", "name": "High", "iconUrl": "x"}
                ]},
                "duedate": {"name": "Due date", "operations": ["set"]},
                "components": {"allowedValues": [{"id": "10", "name": "UI"}, {"name": "no id"}]},
                "customfield_1": {"allowedValues": [{"id": "7", "value": "Option"}]}
            }}),
        );
    let meta = editmeta(&fake.client(), "ENG-1").unwrap();
    assert_eq!(
        fake.requests(),
        [Request::get("/rest/api/3/issue/ENG-1/editmeta")]
    );
    assert_eq!(meta.scope, "ENG-1");
    assert_eq!(meta.one("priority", PRIORITY, "high").unwrap().id, "2");
    assert!(meta.has("duedate"));
    assert!(!meta.has("fixVersions"));
    assert_eq!(meta.one("components", COMPONENTS, "ui").unwrap().id, "10");
    assert!(meta.one("components", COMPONENTS, "no id").is_err());
    assert_eq!(
        meta.one("customfield_1", PRIORITY, "option").unwrap().id,
        "7"
    );
}

#[test]
fn test_editmeta_with_no_fields_has_none() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1/editmeta")
        .reply(200, json!({}));
    let meta = editmeta(&fake.client(), "ENG-1").unwrap();
    assert!(!meta.has("priority"));
}

#[test]
fn test_editmeta_errors_say_what_was_attempted() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1/editmeta")
        .reply(404, json!({"errorMessages": ["Issue does not exist"]}));
    match editmeta(&fake.client(), "ENG-1") {
        Err(ResolveError::Jira(err)) => {
            assert_eq!(err.action, "reading which fields ENG-1 can take");
            assert!(matches!(err.kind, ErrorKind::NotFound { .. }));
        }
        other => panic!("expected a Jira error, got {other:?}"),
    }
}

fn createmeta_request(start: usize) -> Request {
    Request::get("/rest/api/3/issue/createmeta/ENG/issuetypes/10001")
        .query("startAt", start.to_string())
        .query("maxResults", "200")
}

#[test]
fn test_createmeta_reads_every_page() {
    let fake = FakeJira::new();
    fake.on(
        Method::Get,
        "/rest/api/3/issue/createmeta/ENG/issuetypes/10001",
    )
    .query("startAt", "0")
    .reply(
        200,
        json!({"startAt": 0, "total": 2, "fields": [
            {"fieldId": "priority", "allowedValues": [{"id": "2", "name": "High"}]}
        ]}),
    );
    fake.on(
        Method::Get,
        "/rest/api/3/issue/createmeta/ENG/issuetypes/10001",
    )
    .query("startAt", "1")
    .reply(
        200,
        json!({"startAt": 1, "total": 2, "values": [
            {"key": "fixVersions", "allowedValues": [{"id": "5", "name": "1.0"}]}
        ]}),
    );
    let meta = createmeta(&fake.client(), "ENG", "10001", "Task").unwrap();
    assert_eq!(
        fake.requests(),
        [createmeta_request(0), createmeta_request(1)]
    );
    assert_eq!(meta.scope, "a new Task in ENG");
    assert_eq!(meta.one("priority", PRIORITY, "HIGH").unwrap().id, "2");
    assert_eq!(
        meta.one("fixVersions", FIX_VERSIONS, "1.0").unwrap().id,
        "5"
    );
    fake.assert_done();
}

#[test]
fn test_createmeta_stops_on_an_empty_page_or_without_a_total() {
    let fake = FakeJira::new();
    fake.on(
        Method::Get,
        "/rest/api/3/issue/createmeta/ENG/issuetypes/10001",
    )
    .reply(200, json!({"fields": [{"fieldId": "duedate"}]}));
    let meta = createmeta(&fake.client(), "ENG", "10001", "Task").unwrap();
    assert!(meta.has("duedate"));
    assert_eq!(fake.requests().len(), 1);

    let fake = FakeJira::new();
    fake.on(
        Method::Get,
        "/rest/api/3/issue/createmeta/ENG/issuetypes/10001",
    )
    .reply(200, json!({"total": 50, "fields": []}));
    createmeta(&fake.client(), "ENG", "10001", "Task").unwrap();
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_createmeta_reads_at_most_its_page_limit() {
    let fake = FakeJira::new();
    for n in 0..CREATEMETA_PAGES {
        fake.on(
            Method::Get,
            "/rest/api/3/issue/createmeta/ENG/issuetypes/10001",
        )
        .query("startAt", &n.to_string())
        .reply(
            200,
            json!({"total": 100_000, "fields": [{"fieldId": format!("f{n}")}]}),
        );
    }
    let meta = createmeta(&fake.client(), "ENG", "10001", "Task").unwrap();
    assert_eq!(fake.requests().len(), CREATEMETA_PAGES);
    assert!(meta.has("f0") && meta.has(&format!("f{}", CREATEMETA_PAGES - 1)));
}
