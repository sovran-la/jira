use super::super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{ErrorKind, Method, Request, TransportError};
use serde_json::json;

pub(super) fn user(id: &str, name: &str, email: Option<&str>) -> serde_json::Value {
    json!({"accountId": id, "displayName": name, "emailAddress": email})
}

/// Resolved to `id`, named `name`.
pub(super) fn named(id: &str, name: &str) -> Assignee {
    Assignee {
        account_id: id.into(),
        display_name: Some(name.into()),
    }
}

pub(super) fn search_request(query: &str) -> Request {
    Request::get("/rest/api/3/user/search")
        .query("query", query)
        .query("maxResults", "10")
}

#[test]
fn test_account_id_shapes() {
    assert!(is_account_id("5b10ac8d82e05b22cc7d4ef5"));
    assert!(is_account_id("5B10AC8D82E05B22CC7D4EF5"));
    assert!(is_account_id("557058:f58131cb-b67d-43c7-b30d-6b58d40bd077"));
    assert!(is_account_id("712020:F58131CB-B67D-43C7-B30D-6B58D40BD077"));

    for not in [
        "",
        "me",
        "ada",
        "ada@acme.com",
        "Ada Lovelace",
        "5b10ac8d82e05b22cc7d4ef",   // 23
        "5b10ac8d82e05b22cc7d4ef55", // 25
        "5b10ac8d82e05b22cc7d4efg",  // not hex
        ":f58131cb-b67d-43c7-b30d-6b58d40bd077",
        "abc:f58131cb-b67d-43c7-b30d-6b58d40bd077",
        "557058:f58131cb-b67d-43c7-b30d-6b58d40bd07",
        "557058:f58131cbb67d-43c7-b30d-6b58d40bd077",
        "557058:g58131cb-b67d-43c7-b30d-6b58d40bd077",
        "557058:f58131cb-b67d-43c7-b30d-6b58d40bd077-1",
    ] {
        assert!(!is_account_id(not), "{not:?}");
    }
}

#[test]
fn test_me_resolves_through_myself_in_any_case() {
    for me in ["me", " ME "] {
        let fake = FakeJira::new();
        fake.on(Method::Get, "/rest/api/3/myself")
            .reply(200, user("abc", "Ada", None));
        assert_eq!(assignee(&fake.client(), me).unwrap(), named("abc", "Ada"));
        assert_eq!(fake.requests(), [Request::get("/rest/api/3/myself")]);
    }
}

#[test]
fn test_account_id_passes_through_without_a_request() {
    let fake = FakeJira::new();
    let id = "557058:f58131cb-b67d-43c7-b30d-6b58d40bd077";
    let resolved = assignee(&fake.client(), id).unwrap();
    assert_eq!(
        resolved,
        Assignee {
            account_id: id.into(),
            display_name: None
        }
    );
    assert_eq!(resolved.describe(), format!("account ID {id}"));
    assert!(fake.requests().is_empty());
}

#[test]
fn test_email_resolves_through_user_search() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search")
        .reply(200, json!([user("abc", "Ada", Some("ada@acme.com"))]));
    assert_eq!(
        assignee(&fake.client(), "ada@acme.com").unwrap(),
        named("abc", "Ada")
    );
    assert_eq!(fake.requests(), [search_request("ada@acme.com")]);
}

#[test]
fn test_several_matches_prefer_one_exact_display_name_or_email() {
    let users = json!([
        user("a1", "Ada Lovelace", Some("ada@acme.com")),
        user("a2", "Ada", None),
    ]);
    for (query, want) in [
        ("ada", "a2"),
        ("ADA@ACME.COM", "a1"),
        ("Ada Lovelace", "a1"),
    ] {
        let fake = FakeJira::new();
        fake.on(Method::Get, "/rest/api/3/user/search")
            .reply(200, users.clone());
        let resolved = assignee(&fake.client(), query).unwrap();
        assert_eq!(resolved.account_id, want, "{query}");
    }
}

#[test]
fn test_several_matches_without_one_exact_list_the_candidates() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search").reply(
        200,
        json!([
            user("a1", "Ada Lovelace", Some("ada@acme.com")),
            user("a2", "Ada Byron", None),
        ]),
    );
    let err = assignee(&fake.client(), "Ada").unwrap_err();
    let ResolveError::Unresolved(message) = err else {
        panic!("{err:?}")
    };
    assert!(message.contains("more than one"), "{message}");
    assert!(
        message.contains("- Ada Lovelace <ada@acme.com> (account ID a1)"),
        "{message}"
    );
    assert!(message.contains("- Ada Byron (account ID a2)"), "{message}");
}

#[test]
fn test_two_exact_matches_are_still_ambiguous() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search").reply(
        200,
        json!([user("a1", "Ada", None), user("a2", "ada", None)]),
    );
    let err = assignee(&fake.client(), "Ada").unwrap_err().to_string();
    assert!(err.contains("a1") && err.contains("a2"), "{err}");
}

#[test]
fn test_no_match_is_an_error() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search")
        .reply(200, json!([]));
    let err = assignee(&fake.client(), "nobody").unwrap_err().to_string();
    assert!(err.contains("no Jira user matches \"nobody\""), "{err}");
}

#[test]
fn test_lookup_failures_are_jira_errors() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search")
        .fail(TransportError::Connect("refused".into()));
    let err = assignee(&fake.client(), "ada").unwrap_err();
    let ResolveError::Jira(err) = err else {
        panic!("{err:?}")
    };
    assert_eq!(err.action, "looking up user \"ada\"");
    assert!(matches!(err.kind, ErrorKind::Unreachable(_)));

    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(401, json!({}));
    let err = assignee(&fake.client(), "me").unwrap_err();
    assert!(matches!(
        err,
        ResolveError::Jira(Error {
            kind: ErrorKind::Unauthorized,
            ..
        })
    ));
}
