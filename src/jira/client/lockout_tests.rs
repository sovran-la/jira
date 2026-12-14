//! The failed sign-ins that aren't a plain wrong token. A CAPTCHA lockout
//! (`AUTHENTICATION_DENIED`) is [`ErrorKind::SignInLocked`], not
//! [`ErrorKind::Unauthorized`]: the token may be fine. A write Jira answered
//! with a 2xx while marking the sign-in as failed ran as the anonymous user,
//! so it is [`ErrorKind::AppliedAnonymously`], not a plain rejection.

use super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{MAYBE_APPLIED_ANONYMOUSLY, SIGN_IN_LOCKED, TOKEN_REJECTED};
use serde_json::json;
use std::time::Duration;

const ISSUE: &str = "/rest/api/3/issue/ENG-1";

fn with_reason(status: u16, reason: &str) -> Response {
    Response::json(status, &json!({})).header("X-Seraph-LoginReason", reason)
}

/// Send `method` to [`ISSUE`] (with a body unless it's a GET or DELETE)
/// against a fake answering `response`, and return the error kind.
fn kind_for(method: Method, response: Response) -> ErrorKind {
    let fake = FakeJira::new();
    fake.on(method, ISSUE).respond(response);
    let mut request = Request::new(method, ISSUE);
    if matches!(method, Method::Post | Method::Put) {
        request = request.body(json!({"fields": {"summary": "x"}}));
    }
    let err = fake.client().send("changing ENG-1", &request).unwrap_err();
    assert_eq!(err.action, "changing ENG-1");
    fake.assert_done();
    err.kind
}

#[test]
fn test_a_captcha_lockout_is_sign_in_locked_whatever_the_status() {
    for status in [200, 401, 403, 404] {
        assert_eq!(
            kind_for(Method::Get, with_reason(status, "AUTHENTICATION_DENIED")),
            ErrorKind::SignInLocked,
            "{status}"
        );
    }
}

#[test]
fn test_a_captcha_lockout_in_a_list_any_case_counts() {
    for reason in [
        "authentication_denied",
        " AUTHENTICATION_DENIED ",
        "OK, AUTHENTICATION_DENIED",
        "AUTHENTICATED_FAILED, AUTHENTICATION_DENIED",
    ] {
        assert_eq!(
            kind_for(Method::Get, with_reason(404, reason)),
            ErrorKind::SignInLocked,
            "{reason}"
        );
    }
}

#[test]
fn test_a_plain_failed_login_stays_unauthorized() {
    assert_eq!(
        kind_for(Method::Get, with_reason(404, "AUTHENTICATED_FAILED")),
        ErrorKind::Unauthorized
    );
}

#[test]
fn test_a_near_miss_reason_is_not_a_lockout() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).respond(
        Response::json(200, &json!({"key": "ENG-1"}))
            .header("X-Seraph-LoginReason", "AUTHENTICATION_DENIEDX"),
    );
    let value: serde_json::Value = fake
        .client()
        .json("reading ENG-1", &Request::get(ISSUE))
        .unwrap();
    assert_eq!(value["key"], "ENG-1");
}

#[test]
fn test_a_lockout_on_a_429_stops_without_waiting() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .respond(with_reason(429, "AUTHENTICATION_DENIED").header("Retry-After", "3"));
    let err = fake
        .client()
        .send("reading ENG-1", &Request::get(ISSUE))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::SignInLocked);
    assert!(fake.sleeps().is_empty());
    fake.assert_done();
}

#[test]
fn test_a_lockout_after_the_429_wait_is_sign_in_locked() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .respond(Response::json(429, &json!({})).header("Retry-After", "2"));
    fake.on(Method::Get, ISSUE)
        .respond(with_reason(404, "AUTHENTICATION_DENIED"));
    let err = fake
        .client()
        .send("reading ENG-1", &Request::get(ISSUE))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::SignInLocked);
    assert_eq!(fake.sleeps(), [Duration::from_secs(2)]);
    fake.assert_done();
}

#[test]
fn test_a_201_post_with_a_failed_login_may_have_been_applied() {
    assert_eq!(
        kind_for(Method::Post, with_reason(201, "AUTHENTICATED_FAILED")),
        ErrorKind::AppliedAnonymously {
            sign_in_locked: false
        }
    );
}

#[test]
fn test_a_204_put_with_a_failed_login_may_have_been_applied() {
    let response = Response::new(204, "").header("X-Seraph-LoginReason", "AUTHENTICATED_FAILED");
    assert_eq!(
        kind_for(Method::Put, response),
        ErrorKind::AppliedAnonymously {
            sign_in_locked: false
        }
    );
}

#[test]
fn test_a_2xx_delete_with_a_failed_login_may_have_been_applied() {
    let response = Response::new(204, "").header("X-Seraph-LoginReason", "AUTHENTICATED_FAILED");
    assert_eq!(
        kind_for(Method::Delete, response),
        ErrorKind::AppliedAnonymously {
            sign_in_locked: false
        }
    );
}

#[test]
fn test_a_2xx_write_during_a_lockout_may_have_been_applied() {
    assert_eq!(
        kind_for(Method::Post, with_reason(201, "AUTHENTICATION_DENIED")),
        ErrorKind::AppliedAnonymously {
            sign_in_locked: true
        }
    );
}

#[test]
fn test_a_2xx_get_with_a_failed_login_stays_unauthorized() {
    assert_eq!(
        kind_for(Method::Get, with_reason(200, "AUTHENTICATED_FAILED")),
        ErrorKind::Unauthorized
    );
}

#[test]
fn test_a_non_2xx_write_with_a_failed_login_stays_unauthorized() {
    for (method, status) in [
        (Method::Post, 401),
        (Method::Post, 404),
        (Method::Put, 403),
        (Method::Put, 404),
        (Method::Delete, 404),
    ] {
        assert_eq!(
            kind_for(method, with_reason(status, "AUTHENTICATED_FAILED")),
            ErrorKind::Unauthorized,
            "{method} {status}"
        );
    }
}

#[test]
fn test_a_2xx_write_without_a_failed_login_succeeds() {
    for reason in ["OK", "AUTHORISATION_FAILED"] {
        let fake = FakeJira::new();
        fake.on(Method::Post, ISSUE)
            .respond(with_reason(201, reason));
        let request = Request::new(Method::Post, ISSUE).body(json!({}));
        assert!(fake.client().send("x", &request).is_ok(), "{reason}");
    }
}

#[test]
fn test_refused_sign_in_reads_the_header_and_the_method() {
    let get = Request::get(ISSUE);
    let post = Request::new(Method::Post, ISSUE);
    assert_eq!(refused_sign_in(&get, &Response::new(200, "")), None);
    assert_eq!(refused_sign_in(&post, &Response::new(201, "")), None);
    assert_eq!(
        refused_sign_in(&post, &with_reason(500, "AUTHENTICATED_FAILED")),
        Some(ErrorKind::Unauthorized)
    );
    assert_eq!(
        refused_sign_in(&post, &with_reason(500, "AUTHENTICATION_DENIED")),
        Some(ErrorKind::SignInLocked)
    );
}

#[test]
fn test_the_messages_say_what_to_do() {
    assert_eq!(ErrorKind::SignInLocked.to_string(), SIGN_IN_LOCKED);
    assert!(SIGN_IN_LOCKED.contains("CAPTCHA"));
    assert!(SIGN_IN_LOCKED.contains("in a browser"));
    assert!(!SIGN_IN_LOCKED.contains("install"));
    assert!(MAYBE_APPLIED_ANONYMOUSLY.contains("anonymous"));
    assert!(MAYBE_APPLIED_ANONYMOUSLY.contains("check the issue in Jira"));
    let rejected = ErrorKind::AppliedAnonymously {
        sign_in_locked: false,
    };
    assert_eq!(
        rejected.to_string(),
        format!("{TOKEN_REJECTED} {MAYBE_APPLIED_ANONYMOUSLY}")
    );
    let locked = ErrorKind::AppliedAnonymously {
        sign_in_locked: true,
    };
    assert_eq!(
        locked.to_string(),
        format!("{SIGN_IN_LOCKED} {MAYBE_APPLIED_ANONYMOUSLY}")
    );
}
