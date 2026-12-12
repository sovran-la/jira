//! A `user/search` result is taken only on an exact display name or email,
//! even when it's the only one: the search matches prefixes, so "Ann" would
//! otherwise silently assign Annika.

use super::super::*;
use super::assignee::{named, search_request, user};
use crate::jira::Method;
use crate::jira::fake::FakeJira;
use serde_json::{Value, json};

fn search(users: Value, input: &str) -> Result<Assignee, ResolveError> {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search")
        .reply(200, users);
    let result = assignee(&fake.client(), input);
    assert_eq!(fake.requests(), [search_request(input.trim())]);
    result
}

fn unresolved(result: Result<Assignee, ResolveError>) -> String {
    match result {
        Err(ResolveError::Unresolved(message)) => message,
        other => panic!("expected Unresolved, got {other:?}"),
    }
}

#[test]
fn test_a_lone_partial_match_is_refused_with_the_candidate() {
    let message = unresolved(search(
        json!([user("a9", "Annika Berg", Some("annika@acme.com"))]),
        "Ann",
    ));
    assert_eq!(
        message,
        "no Jira user is exactly \"Ann\"; the only partial match is below. If that's who \
         is meant, pass their full display name, email or account ID:\n\
         - Annika Berg <annika@acme.com> (account ID a9)"
    );
}

#[test]
fn test_a_lone_exact_display_name_is_taken_in_any_case() {
    for input in ["Ada Lovelace", "ada lovelace", " ADA LOVELACE "] {
        let resolved = search(json!([user("abc", "Ada Lovelace", None)]), input).unwrap();
        assert_eq!(resolved, named("abc", "Ada Lovelace"), "{input}");
    }
}

#[test]
fn test_a_lone_exact_email_is_taken_in_any_case() {
    let resolved = search(
        json!([user("abc", "Ada Lovelace", Some("ada@acme.com"))]),
        "ADA@acme.COM",
    )
    .unwrap();
    assert_eq!(resolved, named("abc", "Ada Lovelace"));
}

#[test]
fn test_a_lone_result_with_a_hidden_email_is_taken_for_a_full_email() {
    let resolved = search(json!([user("abc", "Ada Lovelace", None)]), "ada@acme.com").unwrap();
    assert_eq!(resolved, named("abc", "Ada Lovelace"));
}

#[test]
fn test_a_lone_result_is_refused_for_a_partial_email() {
    // A prefix of an address, or one whose visible email differs.
    for (input, email) in [
        ("ada@acme", None),
        ("ada@", None),
        ("@acme.com", None),
        ("ada@acme.", None),
        ("ada@acme.com", Some("ada@acme.com.au")),
    ] {
        let message = unresolved(search(json!([user("abc", "Ada Lovelace", email)]), input));
        assert!(message.contains("only partial match"), "{input}: {message}");
        assert!(message.contains("(account ID abc)"), "{input}: {message}");
    }
}

#[test]
fn test_several_results_with_no_exact_one_are_refused() {
    let message = unresolved(search(
        json!([
            user("a1", "Annika Berg", None),
            user("a2", "Anne Shirley", None)
        ]),
        "Ann",
    ));
    assert!(message.contains("matches more than one"), "{message}");
}
