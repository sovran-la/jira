//! A CAPTCHA lockout during install: setup stops at once with the browser
//! fix, rather than spending the remaining tries (each another failed sign-in
//! against a locked account) and blaming the token.

use super::account_tests::{ask, creds};
use super::*;
use crate::jira::Response;
use crate::setup::account::{MAX_TRIES, sign_in_locked};

fn locked(fake: &FakeJira, status: u16) {
    fake.on(Method::Get, "/rest/api/3/myself").respond(
        Response::json(status, &json!({})).header("X-Seraph-LoginReason", "AUTHENTICATION_DENIED"),
    );
}

fn stopped_with(result: Result<crate::setup::account::Account, Stop>) -> String {
    match result {
        Err(Stop::Failed(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_a_lockout_stops_at_once_with_the_browser_fix() {
    for status in [401, 403] {
        let fake = FakeJira::new();
        locked(&fake, status);
        let asked = ask(&fake, &format!("{EMAIL}\n"), &[TOKEN], None, None);
        let message = stopped_with(asked.result);
        assert_eq!(message, sign_in_locked(SITE), "{status}");
        assert_eq!(fake.requests().len(), 1, "no retry after a lockout");
        assert!(!asked.out.contains("Try again"), "{}", asked.out);
        fake.assert_done();
    }
}

#[test]
fn test_a_lockout_after_a_rejection_stops_without_the_last_try() {
    let fake = FakeJira::new();
    rejected(&fake);
    locked(&fake, 403);
    let lines = format!("{EMAIL}\n\n");
    let asked = ask(&fake, &lines, &["typo-token", TOKEN], None, None);
    assert_eq!(stopped_with(asked.result), sign_in_locked(SITE));
    assert_eq!(
        asked.credentials,
        [creds(EMAIL, "typo-token"), creds(EMAIL, TOKEN)]
    );
    const { assert!(MAX_TRIES > 2, "a third try was left and not used") };
    fake.assert_done();
}

#[test]
fn test_a_lockout_on_the_saved_token_stops_too() {
    let fake = FakeJira::new();
    locked(&fake, 403);
    let asked = ask(&fake, "\n", &[""], Some(EMAIL), Some("old-token"));
    assert_eq!(stopped_with(asked.result), sign_in_locked(SITE));
    assert_eq!(asked.credentials, [creds(EMAIL, "old-token")]);
}

#[test]
fn test_the_lockout_message_names_the_site_and_the_fix() {
    let message = sign_in_locked(SITE);
    assert!(message.contains(SITE), "{message}");
    assert!(message.contains("CAPTCHA"), "{message}");
    assert!(message.contains("in a browser"), "{message}");
    assert!(message.contains("sovran_jira install again"), "{message}");
    assert!(!message.contains("API token"), "{message}");
}
