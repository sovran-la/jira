//! The failed sign-ins that aren't a plain 401, for every tool: a CAPTCHA
//! lockout is its own non-error instruction, and a write Jira answered with
//! success while signed out says the change may have landed anonymously.

use super::errors::first_call;
use super::{call, ok, ready, valid_args};
use crate::jira::fake::FakeJira;
use crate::jira::{MAYBE_APPLIED_ANONYMOUSLY, Method, Response, SIGN_IN_LOCKED, TOKEN_REJECTED};
use crate::tools::TOOL_NAMES;
use serde_json::json;

fn with_reason(response: Response, reason: &str) -> Response {
    response.header("X-Seraph-LoginReason", reason)
}

#[test]
fn test_a_captcha_lockout_is_its_own_reply_not_an_error() {
    for status in [200, 403, 404] {
        for name in TOOL_NAMES {
            let fake = FakeJira::new();
            let (method, path, action) = first_call(name);
            let body = json!({"issues": [], "isLast": true});
            fake.on(method, path).respond(with_reason(
                Response::json(status, &body),
                "AUTHENTICATION_DENIED",
            ));
            let reply = ok(call(name, valid_args(name), &ready(&fake)));
            let expected = if status == 200 && method != Method::Get {
                format!("{action}: {SIGN_IN_LOCKED} {MAYBE_APPLIED_ANONYMOUSLY}")
            } else {
                SIGN_IN_LOCKED.to_string()
            };
            assert_eq!(reply, expected, "{name} {status}");
            assert!(!reply.contains("install"), "{name}");
            assert_eq!(fake.requests().len(), 1, "{name} {status}");
        }
    }
}

#[test]
fn test_a_201_comment_while_signed_out_may_have_landed() {
    let fake = FakeJira::new();
    fake.on(Method::Post, "/rest/api/3/issue/ENG-1/comment")
        .respond(with_reason(
            Response::json(201, &json!({"id": "1"})),
            "AUTHENTICATED_FAILED",
        ));
    let reply = ok(call(
        "jira_comment",
        valid_args("jira_comment"),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        format!("commenting on ENG-1: {TOKEN_REJECTED} {MAYBE_APPLIED_ANONYMOUSLY}")
    );
    assert_eq!(fake.requests().len(), 1);
    fake.assert_done();
}

#[test]
fn test_a_204_edit_while_signed_out_may_have_landed() {
    let fake = FakeJira::new();
    fake.on(Method::Put, "/rest/api/3/issue/ENG-1")
        .respond(with_reason(Response::new(204, ""), "AUTHENTICATED_FAILED"));
    let reply = ok(call("jira_edit", valid_args("jira_edit"), &ready(&fake)));
    assert_eq!(
        reply,
        format!("updating ENG-1: {TOKEN_REJECTED} {MAYBE_APPLIED_ANONYMOUSLY}")
    );
    assert_eq!(fake.requests().len(), 1, "no read-back after the write");
    fake.assert_done();
}

#[test]
fn test_a_201_create_during_a_lockout_may_have_landed() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/createmeta/ENG/issuetypes")
        .reply(200, json!({"issueTypes": [{"id": "1", "name": "Task"}]}));
    fake.on(Method::Post, "/rest/api/3/issue")
        .respond(with_reason(
            Response::json(201, &json!({"id": "10001", "key": "ENG-9"})),
            "AUTHENTICATION_DENIED",
        ));
    let reply = ok(call(
        "jira_create",
        valid_args("jira_create"),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        format!("creating the issue in ENG: {SIGN_IN_LOCKED} {MAYBE_APPLIED_ANONYMOUSLY}")
    );
    fake.assert_done();
}

#[test]
fn test_a_signed_out_read_is_still_the_plain_rerun_reply() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .respond(with_reason(
            Response::json(200, &json!({"key": "ENG-1"})),
            "AUTHENTICATED_FAILED",
        ));
    let reply = ok(call("jira_view", valid_args("jira_view"), &ready(&fake)));
    assert_eq!(reply, TOKEN_REJECTED);
}
