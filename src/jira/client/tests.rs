//! Status mapping, the 429 retry and decoding, driven through the fake so the
//! same `Client` code the real site uses is what's under test.

use super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{ErrorKind, FORBIDDEN, Method, TOKEN_REJECTED, TransportError, types::User};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MYSELF: &str = "/rest/api/3/myself";

pub(super) fn get_myself(fake: &FakeJira) -> Result<User, Error> {
    fake.client().json("reading you", &Request::get(MYSELF))
}

pub(super) fn script(fake: &FakeJira, status: u16, body: Value) {
    fake.on(Method::Get, MYSELF).reply(status, body);
}

pub(super) fn err_kind(result: Result<User, Error>) -> ErrorKind {
    let err = result.expect_err("expected an error");
    assert_eq!(err.action, "reading you");
    err.kind
}

#[test]
fn test_200_decodes() {
    let fake = FakeJira::new();
    script(&fake, 200, json!({"accountId": "a1", "displayName": "Ada"}));
    let user = get_myself(&fake).unwrap();
    assert_eq!(user.account_id, "a1");
    assert_eq!(user.display_name, "Ada");
    assert_eq!(fake.requests().len(), 1);
    assert!(fake.sleeps().is_empty());
}

#[test]
fn test_any_2xx_is_success() {
    let fake = FakeJira::new();
    fake.on(Method::Put, "/rest/api/3/issue/ENG-1")
        .respond(Response::new(204, Vec::new()));
    let request = Request::put("/rest/api/3/issue/ENG-1", json!({"fields": {}}));
    fake.client()
        .send_ignoring_body("editing ENG-1", &request)
        .unwrap();
}

#[test]
fn test_400_reports_error_messages_and_errors_as_written() {
    let fake = FakeJira::new();
    script(
        &fake,
        400,
        json!({
            "errorMessages": ["Field 'x' is bad."],
            "errors": {"summary": "You must specify a summary of the issue.", "assignee": "No."}
        }),
    );
    let err = get_myself(&fake).unwrap_err();
    let mut errors = BTreeMap::new();
    errors.insert("assignee".to_string(), "No.".to_string());
    errors.insert(
        "summary".to_string(),
        "You must specify a summary of the issue.".to_string(),
    );
    assert_eq!(
        err.kind,
        ErrorKind::Jira {
            status: 400,
            error_messages: vec!["Field 'x' is bad.".into()],
            errors,
        }
    );
    assert_eq!(
        err.to_string(),
        "reading you: Jira returned 400: Field 'x' is bad.; assignee: No.; \
         summary: You must specify a summary of the issue."
    );
}

#[test]
fn test_401_is_unauthorized_with_the_rerun_install_message() {
    let fake = FakeJira::new();
    script(&fake, 401, json!({"errorMessages": ["nope"]}));
    let err = get_myself(&fake).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Unauthorized);
    assert_eq!(err.to_string(), format!("reading you: {TOKEN_REJECTED}"));
    assert!(TOKEN_REJECTED.contains("sovran_jira install"));
    assert!(TOKEN_REJECTED.contains("expired"));
    assert_eq!(fake.requests().len(), 1, "a 401 is not retried");
}

#[test]
fn test_403_is_forbidden() {
    let fake = FakeJira::new();
    script(&fake, 403, json!({}));
    let err = get_myself(&fake).unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::Forbidden {
            error_messages: vec![]
        }
    );
    assert_eq!(
        err.to_string(),
        "reading you: the account lacks permission for that issue or project"
    );
}

#[test]
fn test_403_keeps_what_jira_said() {
    let fake = FakeJira::new();
    script(&fake, 403, json!({"errorMessages": ["You can't."]}));
    let text = get_myself(&fake).unwrap_err().to_string();
    assert_eq!(
        text,
        format!("reading you: {FORBIDDEN} (Jira said: You can't.)")
    );
}

#[test]
fn test_404_reports_jiras_message() {
    let fake = FakeJira::new();
    let said = "Issue does not exist or you do not have permission to see it.";
    script(&fake, 404, json!({"errorMessages": [said], "errors": {}}));
    let err = get_myself(&fake).unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::NotFound {
            error_messages: vec![said.into()]
        }
    );
    assert_eq!(err.to_string(), format!("reading you: {said}"));
}

#[test]
fn test_404_without_a_body() {
    let fake = FakeJira::new();
    fake.on(Method::Get, MYSELF).respond(Response::new(404, ""));
    let err = get_myself(&fake).unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::NotFound {
            error_messages: vec![]
        }
    );
    assert_eq!(
        err.to_string(),
        "reading you: Jira says it doesn't exist (404)"
    );
}

#[test]
fn test_500_with_an_html_body_keeps_a_short_snippet() {
    let fake = FakeJira::new();
    let page = format!("<html>{}</html>", "x".repeat(500));
    fake.on(Method::Get, MYSELF)
        .respond(Response::new(500, page));
    let ErrorKind::Jira {
        status,
        error_messages,
        errors,
    } = err_kind(get_myself(&fake))
    else {
        panic!("expected Jira");
    };
    assert_eq!(status, 500);
    assert!(errors.is_empty());
    assert_eq!(error_messages.len(), 1);
    assert!(error_messages[0].starts_with("<html>xxx"));
    assert!(error_messages[0].ends_with("..."));
    assert_eq!(error_messages[0].chars().count(), 203);
}

#[test]
fn test_500_without_a_body() {
    let fake = FakeJira::new();
    fake.on(Method::Get, MYSELF)
        .respond(Response::new(503, "  \n"));
    assert_eq!(
        get_myself(&fake).unwrap_err().to_string(),
        "reading you: Jira returned 503 with no error message"
    );
}

#[test]
fn test_transport_error_is_unreachable_and_not_retried() {
    let fake = FakeJira::new();
    fake.on(Method::Get, MYSELF)
        .fail(TransportError::Connect("connection refused".into()));
    let err = get_myself(&fake).unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::Unreachable(TransportError::Connect("connection refused".into()))
    );
    assert_eq!(
        err.to_string(),
        "reading you: couldn't reach Jira (could not connect: connection refused)"
    );
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_garbage_json_on_200_is_decode() {
    let fake = FakeJira::new();
    fake.on(Method::Get, MYSELF)
        .respond(Response::new(200, "<html>not json"));
    let ErrorKind::Decode(message) = err_kind(get_myself(&fake)) else {
        panic!("expected Decode");
    };
    assert!(!message.is_empty());
}

#[test]
fn test_wrong_shape_on_200_is_decode() {
    let fake = FakeJira::new();
    script(&fake, 200, json!({"displayName": "no account id"}));
    let err = get_myself(&fake).unwrap_err();
    assert!(matches!(err.kind, ErrorKind::Decode(_)));
    assert!(err.to_string().contains("accountId"), "{err}");
    assert!(
        err.to_string().starts_with("reading you: Jira's response"),
        "{err}"
    );
}
