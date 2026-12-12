use super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{ErrorKind, Method, TransportError};
use serde_json::json;

fn user(id: &str, name: &str, email: Option<&str>) -> serde_json::Value {
    json!({"accountId": id, "displayName": name, "emailAddress": email})
}

fn search_request(query: &str) -> Request {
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
        assert_eq!(assignee(&fake.client(), me).unwrap(), "abc");
        assert_eq!(fake.requests(), [Request::get("/rest/api/3/myself")]);
    }
}

#[test]
fn test_account_id_passes_through_without_a_request() {
    let fake = FakeJira::new();
    let id = "557058:f58131cb-b67d-43c7-b30d-6b58d40bd077";
    assert_eq!(assignee(&fake.client(), id).unwrap(), id);
    assert!(fake.requests().is_empty());
}

#[test]
fn test_email_resolves_through_user_search() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search")
        .reply(200, json!([user("abc", "Ada", Some("ada@acme.com"))]));
    assert_eq!(assignee(&fake.client(), "ada@acme.com").unwrap(), "abc");
    assert_eq!(fake.requests(), [search_request("ada@acme.com")]);
}

#[test]
fn test_single_display_name_match_is_taken() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search")
        .reply(200, json!([user("abc", "Ada Lovelace", None)]));
    assert_eq!(assignee(&fake.client(), "Ada").unwrap(), "abc");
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
        assert_eq!(assignee(&fake.client(), query).unwrap(), want, "{query}");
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

fn types() -> Vec<IssueType> {
    [
        ("1", "Task", false),
        ("2", "Bug", false),
        ("3", "Sub-Task", true),
    ]
    .into_iter()
    .map(|(id, name, subtask)| IssueType {
        id: id.into(),
        name: name.into(),
        subtask,
    })
    .collect()
}

#[test]
fn test_issue_type_defaults_to_task() {
    assert_eq!(issue_type(&types(), None, false, "ENG").unwrap().id, "1");
}

#[test]
fn test_issue_type_matches_ignoring_case_and_space() {
    let types = types();
    assert_eq!(
        issue_type(&types, Some(" bug "), false, "ENG").unwrap().id,
        "2"
    );
    assert_eq!(
        issue_type(&types, Some("Sub-task"), true, "ENG")
            .unwrap()
            .id,
        "3"
    );
    assert_eq!(
        issue_type(&types, Some("SUB-TASK"), true, "ENG")
            .unwrap()
            .id,
        "3"
    );
}

#[test]
fn test_issue_type_no_match_lists_the_types() {
    let err = issue_type(&types(), Some("Story"), false, "ENG").unwrap_err();
    assert_eq!(
        err,
        "ENG has no issue type named \"Story\". Issue types in ENG: Task, Bug, Sub-Task"
    );
}

#[test]
fn test_with_a_parent_the_default_is_the_subtask_type() {
    assert_eq!(issue_type(&types(), None, true, "ENG").unwrap().id, "3");
}

#[test]
fn test_with_a_parent_a_non_subtask_type_is_refused() {
    let err = issue_type(&types(), Some("Bug"), true, "ENG").unwrap_err();
    assert!(err.contains("\"Bug\" isn't a sub-task type"), "{err}");
    assert!(err.contains("Sub-task types in ENG: Sub-Task"), "{err}");
}

#[test]
fn test_without_a_parent_a_subtask_type_is_refused() {
    let err = issue_type(&types(), Some("sub-task"), false, "ENG").unwrap_err();
    assert!(err.contains("needs `parent`"), "{err}");
}

#[test]
fn test_with_a_parent_no_or_several_subtask_types_are_errors() {
    let plain: Vec<IssueType> = types().into_iter().filter(|t| !t.subtask).collect();
    let err = issue_type(&plain, None, true, "OPS").unwrap_err();
    assert!(err.contains("OPS has no sub-task issue type"), "{err}");

    let mut two = types();
    two.push(IssueType {
        id: "4".into(),
        name: "Chore".into(),
        subtask: true,
    });
    let err = issue_type(&two, None, true, "ENG").unwrap_err();
    assert!(err.contains("more than one sub-task issue type"), "{err}");
    assert!(err.contains("Sub-Task, Chore"), "{err}");
}

#[test]
fn test_issue_type_with_no_types_says_none() {
    let err = issue_type(&[], None, false, "ENG").unwrap_err();
    assert!(err.ends_with("Issue types in ENG: none"), "{err}");
}

fn link_types() -> Vec<LinkType> {
    [
        ("Blocks", "is blocked by", "blocks"),
        ("Relates", "relates to", "relates to"),
        ("Duplicate", "is duplicated by", "duplicates"),
    ]
    .into_iter()
    .map(|(name, inward, outward)| LinkType {
        id: Some(name.to_lowercase()),
        name: name.into(),
        inward: inward.into(),
        outward: outward.into(),
    })
    .collect()
}

#[test]
fn test_relation_outward_and_inward() {
    let types = link_types();
    let r = relation(&types, " Blocks ").unwrap();
    assert_eq!(
        (r.link_type.name.as_str(), r.direction),
        ("Blocks", Direction::Outward)
    );
    assert_eq!(r.phrase(), "blocks");
    assert!(!r.is_symmetric());

    let r = relation(&types, "IS BLOCKED BY").unwrap();
    assert_eq!(
        (r.link_type.name.as_str(), r.direction),
        ("Blocks", Direction::Inward)
    );
    assert_eq!(r.phrase(), "is blocked by");
}

#[test]
fn test_a_phrase_both_sides_share_is_outward_and_symmetric() {
    let r = relation(&link_types(), "relates to").unwrap();
    assert_eq!(r.direction, Direction::Outward);
    assert!(r.is_symmetric());
}

#[test]
fn test_relation_no_match_lists_every_phrase() {
    let err = relation(&link_types(), "causes").unwrap_err();
    assert!(
        err.contains("no link type has the phrase \"causes\""),
        "{err}"
    );
    for line in [
        "- \"blocks\" / \"is blocked by\" (Blocks)",
        "- \"relates to\" / \"relates to\" (Relates)",
        "- \"duplicates\" / \"is duplicated by\" (Duplicate)",
    ] {
        assert!(err.contains(line), "{line} in {err}");
    }
}

#[test]
fn test_relation_matching_several_types_is_ambiguous() {
    let mut types = link_types();
    types.push(LinkType {
        id: Some("x".into()),
        name: "Blocker".into(),
        inward: "is blocked by".into(),
        outward: "blocks".into(),
    });
    let err = relation(&types, "blocks").unwrap_err();
    assert!(err.contains("more than one link type"), "{err}");
    assert!(
        err.contains("(Blocks)") && err.contains("(Blocker)"),
        "{err}"
    );
    assert!(!err.contains("Relates"), "{err}");
}

#[test]
fn test_link_ends_put_from_inward_for_an_outward_phrase() {
    assert_eq!(
        link_ends(Direction::Outward, "ENG-1", "ENG-2"),
        LinkEnds {
            inward_issue: "ENG-1",
            outward_issue: "ENG-2"
        }
    );
    assert_eq!(
        link_ends(Direction::Inward, "ENG-1", "ENG-2"),
        LinkEnds {
            inward_issue: "ENG-2",
            outward_issue: "ENG-1"
        }
    );
}

#[test]
fn test_reading_an_entry() {
    let other = IssueRef {
        key: "ENG-2".into(),
        fields: None,
    };
    let outward = IssueLink {
        outward_issue: Some(other.clone()),
        ..Default::default()
    };
    assert_eq!(reading(&outward), Some((Direction::Outward, &other)));
    let inward = IssueLink {
        inward_issue: Some(other.clone()),
        ..Default::default()
    };
    assert_eq!(reading(&inward), Some((Direction::Inward, &other)));
    assert_eq!(reading(&IssueLink::default()), None);
}
