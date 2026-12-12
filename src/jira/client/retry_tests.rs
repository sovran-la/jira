//! The 429 path: one wait for `Retry-After`, one retry, then report.

use super::tests::{err_kind, get_myself, script};
use super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{ErrorKind, Method, TransportError, types::User};
use serde_json::json;

const MYSELF: &str = "/rest/api/3/myself";

#[test]
fn test_429_then_200_waits_retry_after_once() {
    let fake = FakeJira::new();
    fake.on(Method::Get, MYSELF)
        .respond(Response::json(429, &json!({})).header("Retry-After", "7"));
    script(&fake, 200, json!({"accountId": "a1"}));
    assert_eq!(get_myself(&fake).unwrap().account_id, "a1");
    assert_eq!(fake.sleeps(), vec![Duration::from_secs(7)]);
    assert_eq!(fake.requests().len(), 2);
    assert_eq!(
        fake.requests()[0],
        fake.requests()[1],
        "the retry is the same request"
    );
}

#[test]
fn test_429_twice_is_rate_limited_after_one_wait() {
    let fake = FakeJira::new();
    for _ in 0..2 {
        fake.on(Method::Get, MYSELF)
            .respond(Response::json(429, &json!({})).header("Retry-After", "3"));
    }
    let err = get_myself(&fake).unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::RateLimited {
            waited: Duration::from_secs(3)
        }
    );
    assert!(
        err.to_string()
            .starts_with("reading you: Jira is rate-limiting"),
        "{err}"
    );
    assert!(err.to_string().contains("3s"), "{err}");
    assert_eq!(fake.sleeps(), vec![Duration::from_secs(3)]);
    assert_eq!(fake.requests().len(), 2);
}

#[test]
fn test_429_then_another_error_reports_that_error() {
    let fake = FakeJira::new();
    fake.on(Method::Get, MYSELF)
        .respond(Response::json(429, &json!({})));
    script(&fake, 401, json!({}));
    assert_eq!(err_kind(get_myself(&fake)), ErrorKind::Unauthorized);
    assert_eq!(fake.sleeps(), vec![DEFAULT_RETRY_AFTER]);
}

#[test]
fn test_429_then_transport_error_is_unreachable() {
    let fake = FakeJira::new();
    fake.on(Method::Get, MYSELF)
        .respond(Response::json(429, &json!({})));
    fake.on(Method::Get, MYSELF)
        .fail(TransportError::Timeout("slow".into()));
    assert_eq!(
        err_kind(get_myself(&fake)),
        ErrorKind::Unreachable(TransportError::Timeout("slow".into()))
    );
}

fn wait_for(header: Option<&str>) -> Duration {
    let mut response = Response::new(429, "");
    if let Some(value) = header {
        response = response.header("Retry-After", value);
    }
    retry_after(&response)
}

#[test]
fn test_retry_after_parsing() {
    assert_eq!(wait_for(Some("2")), Duration::from_secs(2));
    assert_eq!(wait_for(Some(" 12 ")), Duration::from_secs(12));
    assert_eq!(wait_for(Some("0")), Duration::ZERO);
    assert_eq!(wait_for(Some("60")), MAX_RETRY_AFTER);
    assert_eq!(wait_for(None), DEFAULT_RETRY_AFTER);
    assert_eq!(wait_for(Some("")), DEFAULT_RETRY_AFTER);
    assert_eq!(wait_for(Some("soon")), DEFAULT_RETRY_AFTER);
    assert_eq!(wait_for(Some("-5")), DEFAULT_RETRY_AFTER);
    assert_eq!(wait_for(Some("1.5")), DEFAULT_RETRY_AFTER);
    assert_eq!(
        wait_for(Some("Wed, 21 Oct 2026 07:28:00 GMT")),
        DEFAULT_RETRY_AFTER
    );
    assert_eq!(wait_for(Some("3600")), MAX_RETRY_AFTER);
    assert_eq!(wait_for(Some("99999999999999999999999")), MAX_RETRY_AFTER);
}

#[test]
fn test_retry_after_header_name_is_case_insensitive() {
    let response = Response {
        status: 429,
        headers: vec![("RETRY-AFTER".into(), "4".into())],
        body: Vec::new(),
    };
    assert_eq!(retry_after(&response), Duration::from_secs(4));
}

#[test]
fn test_client_new_sleeps_for_real_by_default() {
    // A zero wait keeps this fast while still going through std::thread::sleep.
    let fake = FakeJira::new();
    fake.on(Method::Get, MYSELF)
        .respond(Response::json(429, &json!({})).header("Retry-After", "0"));
    script(&fake, 200, json!({"accountId": "a1"}));
    let client = Client::new(fake.clone());
    let user: User = client.json("reading you", &Request::get(MYSELF)).unwrap();
    assert_eq!(user.account_id, "a1");
    assert!(
        fake.sleeps().is_empty(),
        "Client::new doesn't record into the fake"
    );
}
