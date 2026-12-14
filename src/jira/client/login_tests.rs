//! A wrong or expired token is [`ErrorKind::Unauthorized`] even when Jira
//! doesn't answer 401. Jira Cloud only sends a 401 from `/myself`; elsewhere
//! it serves the request as an anonymous user and says so in
//! `X-Seraph-LoginReason`, as the live suite observed: an issue read is a 404
//! "does not exist", a search or the link types a 200 with nothing in it.

use super::tests::{err_kind, get_myself};
use super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{ErrorKind, Method};
use serde_json::json;
use std::time::Duration;

const ISSUE: &str = "/rest/api/3/issue/ENG-1";

fn reply_with_reason(fake: &FakeJira, status: u16, body: serde_json::Value, reason: &str) {
    fake.on(Method::Get, ISSUE)
        .respond(Response::json(status, &body).header("X-Seraph-LoginReason", reason));
}

fn read_issue(fake: &FakeJira) -> Result<serde_json::Value, Error> {
    fake.client().json("reading ENG-1", &Request::get(ISSUE))
}

#[test]
fn test_a_404_from_a_failed_login_is_unauthorized_not_missing() {
    let fake = FakeJira::new();
    let body =
        json!({"errorMessages": ["Issue does not exist or you do not have permission to see it."]});
    reply_with_reason(&fake, 404, body, "AUTHENTICATED_FAILED");
    let err = read_issue(&fake).unwrap_err();
    assert_eq!(err.action, "reading ENG-1");
    assert_eq!(err.kind, ErrorKind::Unauthorized);
}

#[test]
fn test_a_200_from_a_failed_login_is_unauthorized_not_empty() {
    let fake = FakeJira::new();
    reply_with_reason(
        &fake,
        200,
        json!({"issues": [], "isLast": true}),
        "AUTHENTICATED_FAILED",
    );
    assert_eq!(read_issue(&fake).unwrap_err().kind, ErrorKind::Unauthorized);
}

#[test]
fn test_a_401_with_the_reason_is_still_unauthorized() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself").respond(
        Response::new(401, "Client must be authenticated to access this resource.")
            .header("X-Seraph-LoginReason", "AUTHENTICATED_FAILED"),
    );
    assert_eq!(err_kind(get_myself(&fake)), ErrorKind::Unauthorized);
}

#[test]
fn test_a_captcha_lockout_is_unauthorized() {
    let fake = FakeJira::new();
    reply_with_reason(&fake, 403, json!({}), "AUTHENTICATION_DENIED");
    assert_eq!(read_issue(&fake).unwrap_err().kind, ErrorKind::Unauthorized);
}

#[test]
fn test_any_failing_reason_in_a_list_any_case_counts() {
    for reason in [
        "authenticated_failed",
        "OK, AUTHENTICATED_FAILED",
        " AUTHENTICATION_DENIED ",
    ] {
        let fake = FakeJira::new();
        reply_with_reason(&fake, 200, json!({}), reason);
        assert_eq!(
            read_issue(&fake).unwrap_err().kind,
            ErrorKind::Unauthorized,
            "{reason}"
        );
    }
}

#[test]
fn test_other_reasons_leave_the_status_to_decide() {
    // Signed in fine (`OK`), or signed in but not allowed (`AUTHORISATION_FAILED`,
    // a permission problem, not a token one).
    let fake = FakeJira::new();
    reply_with_reason(&fake, 200, json!({"key": "ENG-1"}), "OK");
    assert_eq!(read_issue(&fake).unwrap()["key"], "ENG-1");

    let fake = FakeJira::new();
    reply_with_reason(&fake, 403, json!({}), "AUTHORISATION_FAILED");
    assert!(matches!(
        read_issue(&fake).unwrap_err().kind,
        ErrorKind::Forbidden { .. }
    ));

    let fake = FakeJira::new();
    reply_with_reason(&fake, 404, json!({}), "AUTHENTICATED_FAILEDX");
    assert!(matches!(
        read_issue(&fake).unwrap_err().kind,
        ErrorKind::NotFound { .. }
    ));
}

#[test]
fn test_no_reason_header_leaves_the_status_to_decide() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(404, json!({}));
    assert!(matches!(
        read_issue(&fake).unwrap_err().kind,
        ErrorKind::NotFound { .. }
    ));
}

#[test]
fn test_a_failed_login_on_a_429_stops_without_waiting() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).respond(
        Response::json(429, &json!({}))
            .header("Retry-After", "3")
            .header("X-Seraph-LoginReason", "AUTHENTICATED_FAILED"),
    );
    assert_eq!(read_issue(&fake).unwrap_err().kind, ErrorKind::Unauthorized);
    assert!(fake.sleeps().is_empty());
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_a_failed_login_after_the_429_wait_is_unauthorized() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .respond(Response::json(429, &json!({})).header("Retry-After", "2"));
    reply_with_reason(&fake, 200, json!({}), "AUTHENTICATED_FAILED");
    assert_eq!(read_issue(&fake).unwrap_err().kind, ErrorKind::Unauthorized);
    assert_eq!(fake.sleeps(), [Duration::from_secs(2)]);
    fake.assert_done();
}

#[test]
fn test_login_failed_reads_only_the_reason_header() {
    let failed = Response::new(200, "").header("x-seraph-loginreason", "AUTHENTICATED_FAILED");
    assert!(login_failed(&failed));
    let other = Response::new(200, "").header("x-other", "AUTHENTICATED_FAILED");
    assert!(!login_failed(&other));
    assert!(!login_failed(&Response::new(401, "")));
}
