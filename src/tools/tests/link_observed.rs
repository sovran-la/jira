//! `jira_link` against replays of what real Jira Cloud did, as the live
//! suite (`tests/live/links.rs`) observed and pins:
//! - "X blocks Y" shows on X as an entry whose `outwardIssue` is Y, and on Y
//!   as the same link ID with `inwardIssue` X;
//! - POSTing a link that already exists, in either phrasing, is a 201 that
//!   adds nothing: the issue shows the one entry, same ID, before and after.
//!
//! So a repeat is always "Already linked", never a second "Linked".

use super::link::{LINK, TYPES, link_types, post, readback};
use super::{call, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use serde_json::{Value, json};

/// A link entry as Jira Cloud returns it under `fields.issuelinks`: the
/// link's own `self`, the full type, and the other end with a few fields.
fn real_entry(id: &str, end: &str, other: &str) -> Value {
    json!({
        "id": id,
        "self": format!("https://acme.atlassian.net/rest/api/3/issueLink/{id}"),
        "type": {
            "id": "1",
            "name": "Blocks",
            "inward": "is blocked by",
            "outward": "blocks",
            "self": "https://acme.atlassian.net/rest/api/3/issueLinkType/1"
        },
        end: {
            "id": "10010",
            "key": other,
            "self": "https://acme.atlassian.net/rest/api/3/issue/10010",
            "fields": {
                "summary": "The other issue",
                "status": {"name": "To Do"},
                "priority": {"name": "Medium"},
                "issuetype": {"name": "Task", "subtask": false}
            }
        }
    })
}

fn issue(entries: Value) -> Value {
    json!({"id": "10009", "key": "ENG-1", "fields": {"issuelinks": entries}})
}

/// Types, `ENG-1` before, the POST (Jira's empty 201), `ENG-1` after.
fn script(fake: &FakeJira, before: Value, after: Value) {
    fake.on(Method::Get, TYPES).reply(200, link_types());
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, before);
    fake.on(Method::Post, LINK).respond(Response::new(201, ""));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, after);
}

fn requests(inward: &str, outward: &str) -> [Request; 4] {
    [
        Request::get(TYPES),
        readback(),
        post("1", inward, outward),
        readback(),
    ]
}

#[test]
fn test_a_fresh_blocks_link_as_jira_returns_it_is_confirmed() {
    let fake = FakeJira::new();
    let after = issue(json!([real_entry("10001", "outwardIssue", "ENG-2")]));
    script(&fake, issue(json!([])), after);
    let reply = ok(call(
        "jira_link",
        json!({"from": "ENG-1", "relation": "blocks", "to": "ENG-2"}),
        &ready(&fake),
    ));
    assert_eq!(reply, "Linked: ENG-1 blocks ENG-2 (confirmed on ENG-1).");
    assert_eq!(fake.requests(), requests("ENG-1", "ENG-2"));
    fake.assert_done();
}

#[test]
fn test_repeating_the_identical_link_is_already_linked() {
    let fake = FakeJira::new();
    let shown = issue(json!([real_entry("10001", "outwardIssue", "ENG-2")]));
    script(&fake, shown.clone(), shown);
    let reply = ok(call(
        "jira_link",
        json!({"from": "ENG-1", "relation": "blocks", "to": "ENG-2"}),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        "Already linked: ENG-1 blocks ENG-2. ENG-1 showed this link before the call, and \
         Jira added no second one."
    );
    assert_eq!(fake.requests(), requests("ENG-1", "ENG-2"));
    fake.assert_done();
}

/// The blocked issue asks for the same link in its own words: it already
/// shows the link inward, and Jira adds nothing.
#[test]
fn test_the_same_link_in_the_other_phrasing_is_already_linked() {
    let fake = FakeJira::new();
    let shown = issue(json!([real_entry("10001", "inwardIssue", "ENG-2")]));
    script(&fake, shown.clone(), shown);
    let reply = ok(call(
        "jira_link",
        json!({"from": "ENG-1", "relation": "is blocked by", "to": "ENG-2"}),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        "Already linked: ENG-1 is blocked by ENG-2. ENG-1 showed this link before the call, \
         and Jira added no second one."
    );
    // "ENG-1 is blocked by ENG-2": ENG-2 is the blocker, so it goes inward.
    assert_eq!(fake.requests(), requests("ENG-2", "ENG-1"));
    fake.assert_done();
}
