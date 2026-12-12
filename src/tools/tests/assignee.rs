//! `assignee` on create and edit: a lone fuzzy user match is refused before
//! anything is written, and a reply names who was assigned.

use super::create::{types, types_path, types_request};
use super::{SITE, call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use serde_json::json;

fn search_request(query: &str) -> Request {
    Request::get("/rest/api/3/user/search")
        .query("query", query)
        .query("maxResults", "10")
}

fn annika(fake: &FakeJira) {
    fake.on(Method::Get, "/rest/api/3/user/search").reply(
        200,
        json!([{"accountId": "a9", "displayName": "Annika Berg", "emailAddress": "annika@acme.com"}]),
    );
}

#[test]
fn test_create_refuses_a_lone_partial_match_and_creates_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    annika(&fake);
    let message = err(call(
        "jira_create",
        json!({"summary": "x", "assignee": "Ann"}),
        &ready(&fake),
    ));
    assert!(
        message.starts_with("no Jira user is exactly \"Ann\""),
        "{message}"
    );
    assert!(
        message.contains("- Annika Berg <annika@acme.com> (account ID a9)"),
        "{message}"
    );
    assert_eq!(
        fake.requests(),
        [types_request("ENG"), search_request("Ann")]
    );
}

#[test]
fn test_edit_refuses_a_lone_partial_match_and_edits_nothing() {
    let fake = FakeJira::new();
    annika(&fake);
    let message = err(call(
        "jira_edit",
        json!({"key": "ENG-4", "assignee": "Ann"}),
        &ready(&fake),
    ));
    assert!(message.contains("(account ID a9)"), "{message}");
    assert_eq!(fake.requests(), [search_request("Ann")]);
}

#[test]
fn test_edit_names_the_exact_match_it_assigned() {
    let fake = FakeJira::new();
    annika(&fake);
    fake.on(Method::Put, "/rest/api/3/issue/ENG-4")
        .respond(Response::new(204, ""));
    let reply = ok(call(
        "jira_edit",
        json!({"key": "ENG-4", "assignee": "annika berg"}),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        format!("Updated ENG-4: assignee (Annika Berg).\n{SITE}/browse/ENG-4")
    );
    assert_eq!(
        fake.requests()[1].body,
        Some(json!({"fields": {"assignee": {"accountId": "a9"}}}))
    );
}

#[test]
fn test_create_names_the_assignee_after_the_parent() {
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    annika(&fake);
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14").reply(
        200,
        json!({"key": "ENG-14", "fields": {"parent": {"key": "ENG-1"}}}),
    );
    let reply = ok(call(
        "jira_create",
        json!({"summary": "Part", "parent": "ENG-1", "assignee": "annika@acme.com"}),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        format!(
            "Created ENG-14 (Sub-Task) under ENG-1, assigned to Annika Berg: Part\n\
             {SITE}/browse/ENG-14"
        )
    );
}

#[test]
fn test_an_account_id_is_named_by_its_id() {
    let id = "5b10ac8d82e05b22cc7d4ef5";
    let fake = FakeJira::new();
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-3"}));
    fake.on(Method::Put, "/rest/api/3/issue/ENG-3")
        .respond(Response::new(204, ""));
    let created = ok(call(
        "jira_create",
        json!({"summary": "x", "assignee": id}),
        &ready(&fake),
    ));
    assert!(
        created.starts_with(&format!(
            "Created ENG-3 (Task), assigned to account ID {id}: x"
        )),
        "{created}"
    );
    let edited = ok(call(
        "jira_edit",
        json!({"key": "ENG-3", "assignee": id}),
        &ready(&fake),
    ));
    assert!(
        edited.starts_with(&format!("Updated ENG-3: assignee (account ID {id}).")),
        "{edited}"
    );
}
