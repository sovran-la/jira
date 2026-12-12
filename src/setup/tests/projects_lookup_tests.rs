//! Step 4's lookup: each entry is asked for as an exact key first, then
//! searched by key or name.

use super::projects_tests::{ask, keys, searched_by};
use super::*;
use crate::jira::Request;

fn by_key(key: &str) -> Request {
    Request::get("/rest/api/3/project/search").query("keys", key)
}

fn by_query(query: &str) -> Request {
    Request::get("/rest/api/3/project/search").query("query", query)
}

fn permissions(key: &str) -> Request {
    Request::get("/rest/api/3/mypermissions")
        .query("projectKey", key)
        .query("permissions", "BROWSE_PROJECTS,CREATE_ISSUES")
}

#[test]
fn test_an_exact_key_missing_from_the_query_page_is_found_by_key() {
    let fake = FakeJira::new();
    key(&fake, "OPS", "Operations");
    // What a `query` search would answer on a big site: a full page of
    // projects matching "ops" by name, none of them OPS. It is never asked.
    let crowd: Vec<_> = (0..50)
        .map(|n| json!({"id": n.to_string(), "key": format!("OP{n:02}"), "name": "DevOps"}))
        .collect();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .query("query", "ops")
        .reply(200, json!({"values": crowd, "isLast": false}));
    perms(&fake, "OPS", true, true);
    let (result, out) = ask(&fake, "ops\n");
    let chosen = result.unwrap();
    assert_eq!(keys(&chosen), ["OPS"]);
    assert_eq!(chosen.default, "OPS");
    assert!(out.contains("Found OPS - Operations"), "{out}");
    assert!(!out.contains("matches"), "{out}");
    assert_eq!(fake.requests(), [by_key("OPS"), permissions("OPS")]);
    assert_eq!(fake.pending(), ["GET /rest/api/3/project/search?query=ops"]);
}

#[test]
fn test_no_key_match_falls_back_to_the_name_search() {
    let fake = FakeJira::new();
    search(&fake, "Engineering", &[("ENG", "Engineering")]);
    perms(&fake, "ENG", true, true);
    let (result, out) = ask(&fake, "Engineering\n");
    assert_eq!(keys(&result.unwrap()), ["ENG"]);
    assert!(out.contains("Found ENG - Engineering"), "{out}");
    assert_eq!(
        fake.requests(),
        [
            by_key("ENGINEERING"),
            by_query("Engineering"),
            permissions("ENG")
        ]
    );
    fake.assert_done();
}

#[test]
fn test_an_exact_key_on_the_query_page_is_taken_even_among_other_matches() {
    // The key lookup misses, but the name search still holds the exact key:
    // it is taken without asking which one.
    let fake = FakeJira::new();
    search(
        &fake,
        "eng",
        &[("ENGX", "Engine X"), ("ENG", "Engineering")],
    );
    perms(&fake, "ENG", true, true);
    let (result, out) = ask(&fake, "eng\n");
    let chosen = result.unwrap();
    assert_eq!(keys(&chosen), ["ENG"]);
    assert_eq!(chosen.default, "ENG");
    assert!(out.contains("Found ENG - Engineering"), "{out}");
    assert_eq!(
        fake.requests(),
        [by_key("ENG"), by_query("eng"), permissions("ENG")]
    );
    fake.assert_done();
}

#[test]
fn test_several_matches_are_listed_and_one_picked_by_number() {
    let fake = FakeJira::new();
    search(
        &fake,
        "Platform",
        &[
            ("PA", "Platform API"),
            ("PW", "Platform Web"),
            ("PO", "Platform Ops"),
        ],
    );
    perms(&fake, "PW", true, true);
    let (result, out) = ask(&fake, "Platform\nseven\n4\n2\n");
    assert_eq!(keys(&result.unwrap()), ["PW"]);
    assert!(
        out.contains(
            "\"Platform\" matches 3 projects:\n  1. PA - Platform API\n  \
             2. PW - Platform Web\n  3. PO - Platform Ops\n"
        ),
        "{out}"
    );
    assert_eq!(
        out.matches("Please enter a number from 1 to 3.").count(),
        2,
        "{out}"
    );
    fake.assert_done();
}

#[test]
fn test_a_missing_project_can_be_retyped() {
    let fake = FakeJira::new();
    search(&fake, "Opps", &[]);
    search(&fake, "Operations", &[("OPS", "Operations")]);
    perms(&fake, "OPS", true, true);
    let (result, out) = ask(&fake, "Opps\nOperations\n");
    assert_eq!(keys(&result.unwrap()), ["OPS"]);
    assert!(out.contains("No project matches \"Opps\"."), "{out}");
    assert_eq!(searched_by(&fake, "query"), ["Opps", "Operations"]);
    assert_eq!(searched_by(&fake, "keys"), ["OPPS", "OPERATIONS"]);
}

#[test]
fn test_a_retyped_key_is_found_by_key() {
    let fake = FakeJira::new();
    search(&fake, "Opps", &[]);
    key(&fake, "OPS", "Operations");
    perms(&fake, "OPS", true, true);
    let (result, out) = ask(&fake, "Opps\nops\n");
    assert_eq!(keys(&result.unwrap()), ["OPS"]);
    assert!(out.contains("Found OPS - Operations"), "{out}");
    assert_eq!(
        fake.requests(),
        [
            by_key("OPPS"),
            by_query("Opps"),
            by_key("OPS"),
            permissions("OPS")
        ]
    );
    fake.assert_done();
}

#[test]
fn test_a_missing_project_can_be_skipped() {
    let fake = FakeJira::new();
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, true);
    search(&fake, "Nope", &[]);
    let (result, out) = ask(&fake, "ENG, Nope\n\n");
    assert_eq!(keys(&result.unwrap()), ["ENG"]);
    assert!(out.contains("Skipped \"Nope\"."), "{out}");
    fake.assert_done();
}

#[test]
fn test_the_same_project_twice_is_looked_up_and_checked_once() {
    let fake = FakeJira::new();
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, true);
    search(&fake, "Engineering", &[("ENG", "Engineering")]);
    let (result, _) = ask(&fake, "ENG, eng, Engineering\n");
    assert_eq!(keys(&result.unwrap()), ["ENG"]);
    assert_eq!(searched_by(&fake, "keys"), ["ENG", "ENGINEERING"]);
    assert_eq!(searched_by(&fake, "query"), ["Engineering"]);
    fake.assert_done();
}

#[test]
fn test_a_failed_key_lookup_stops() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .reply(500, json!({"errorMessages": ["boom"]}));
    let (result, _) = ask(&fake, "ENG, OPS\n");
    match result {
        Err(Stop::Failed(message)) => assert_eq!(
            message,
            "Couldn't look up projects: looking up project key \"ENG\": Jira returned 500: boom."
        ),
        other => panic!("{other:?}"),
    }
    assert_eq!(fake.requests(), [by_key("ENG")], "nothing after the stop");
}

#[test]
fn test_a_failed_name_search_stops() {
    let fake = FakeJira::new();
    key_miss_then_failure(&fake, "Engineering");
    let (result, _) = ask(&fake, "Engineering, OPS\n");
    match result {
        Err(Stop::Failed(message)) => assert!(message.contains("boom"), "{message}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        fake.requests(),
        [by_key("ENGINEERING"), by_query("Engineering")],
        "nothing after the stop"
    );
}

fn key_miss_then_failure(fake: &FakeJira, query: &str) {
    fake.on(Method::Get, "/rest/api/3/project/search")
        .query("keys", &query.to_uppercase())
        .reply(200, json!({"values": []}));
    fake.on(Method::Get, "/rest/api/3/project/search")
        .query("query", query)
        .reply(500, json!({"errorMessages": ["boom"]}));
}
