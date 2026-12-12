use super::{SITE, call, err, ok, ready};
use crate::adf::markdown_to_adf;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use serde_json::{Value, json};

const PATH: &str = "/rest/api/3/issue/ENG-1";

fn put(fields: Value) -> Request {
    Request::put(PATH, json!({"fields": fields}))
}

fn no_content(fake: &FakeJira) {
    fake.on(Method::Put, PATH).respond(Response::new(204, ""));
}

#[test]
fn test_only_the_summary_is_sent() {
    let fake = FakeJira::new();
    no_content(&fake);
    let reply = ok(call(
        "jira_edit",
        json!({"key": "ENG-1", "summary": " New "}),
        &ready(&fake),
    ));
    assert_eq!(fake.requests(), [put(json!({"summary": "New"}))]);
    assert_eq!(
        reply,
        format!("Updated ENG-1: summary.\n{SITE}/browse/ENG-1")
    );
}

#[test]
fn test_each_field_alone_sends_only_itself() {
    for (args, fields) in [
        (
            json!({"description": "Uses ENG-2"}),
            json!({"description": markdown_to_adf("Uses ENG-2", SITE, &super::config().projects)}),
        ),
        (
            json!({"description": ""}),
            json!({"description": markdown_to_adf("", SITE, &super::config().projects)}),
        ),
        (
            json!({"labels": ["a", " b "]}),
            json!({"labels": ["a", "b"]}),
        ),
        (json!({"labels": []}), json!({"labels": []})),
        (
            json!({"assignee": "557058:f58131cb-b67d-43c7-b30d-6b58d40bd077"}),
            json!({"assignee": {"accountId": "557058:f58131cb-b67d-43c7-b30d-6b58d40bd077"}}),
        ),
    ] {
        let fake = FakeJira::new();
        no_content(&fake);
        let mut args = args;
        args["key"] = json!("ENG-1");
        ok(call("jira_edit", args.clone(), &ready(&fake)));
        assert_eq!(fake.requests(), [put(fields)], "{args}");
    }
}

#[test]
fn test_all_fields_together_with_an_email_assignee() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search")
        .reply(200, json!([{"accountId": "ada-id", "displayName": "Ada"}]));
    no_content(&fake);
    let reply = ok(call(
        "jira_edit",
        json!({"key": "ENG-1", "summary": "S", "description": "D", "assignee": "ada@acme.com", "labels": ["x"]}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [
            Request::get("/rest/api/3/user/search")
                .query("query", "ada@acme.com")
                .query("maxResults", "10"),
            put(json!({
                "summary": "S",
                "description": markdown_to_adf("D", SITE, &super::config().projects),
                "assignee": {"accountId": "ada-id"},
                "labels": ["x"],
            })),
        ]
    );
    assert!(
        reply.starts_with("Updated ENG-1: assignee (Ada), description, labels, summary."),
        "{reply}"
    );
}

#[test]
fn test_nothing_to_change_is_an_error_without_a_request() {
    for args in [
        json!({"key": "ENG-1"}),
        json!({"key": "ENG-1", "assignee": "  ", "summary": null}),
    ] {
        let fake = FakeJira::new();
        let message = err(call("jira_edit", args, &ready(&fake)));
        assert!(message.starts_with("nothing to change"), "{message}");
        assert!(fake.requests().is_empty());
    }
}

#[test]
fn test_blank_summary_is_refused() {
    let fake = FakeJira::new();
    let message = err(call(
        "jira_edit",
        json!({"key": "ENG-1", "summary": " "}),
        &ready(&fake),
    ));
    assert_eq!(message, "`summary` must not be empty");
    assert!(fake.requests().is_empty());
}

#[test]
fn test_ambiguous_assignee_sends_no_edit() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search").reply(
        200,
        json!([{"accountId": "1", "displayName": "Ada A"}, {"accountId": "2", "displayName": "Ada B"}]),
    );
    let message = err(call(
        "jira_edit",
        json!({"key": "ENG-1", "assignee": "Ada"}),
        &ready(&fake),
    ));
    assert!(message.contains("more than one Jira user"), "{message}");
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_raw_says_there_was_no_content() {
    let fake = FakeJira::new();
    no_content(&fake);
    let reply = ok(call(
        "jira_edit",
        json!({"key": "ENG-1", "summary": "S", "raw": true}),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        "Jira answered the edit with no content (a 2xx with an empty body)."
    );
}
