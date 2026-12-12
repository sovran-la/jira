//! Numeric issue IDs where an issue key is accepted (`parent`, `from`,
//! `to`): sent to Jira as `{"id": ...}`, and matched on read-back by ID as
//! well as key, since Jira reads back both and never what was typed.

use super::create::{create_request, types, types_path, types_request};
use super::link::{LINK, TYPES, blocks, entry, link_types, links, readback};
use super::{SITE, call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use serde_json::{Value, json};

fn create_under(fake: &FakeJira, parent: Value) {
    fake.on(Method::Get, &types_path("ENG")).reply(200, types());
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({"id": "2", "key": "ENG-14"}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-14")
        .reply(200, json!({"key": "ENG-14", "fields": {"parent": parent}}));
}

#[test]
fn test_create_under_a_numeric_parent_sends_the_id_and_confirms_by_it() {
    let fake = FakeJira::new();
    create_under(&fake, json!({"id": "10042", "key": "ENG-7"}));
    let reply = ok(call(
        "jira_create",
        json!({"summary": "Part", "parent": "10042"}),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        format!("Created ENG-14 (Sub-Task) under ENG-7: Part\n{SITE}/browse/ENG-14")
    );
    assert_eq!(
        fake.requests(),
        [
            types_request("ENG"),
            create_request(json!({
                "project": {"key": "ENG"},
                "summary": "Part",
                "issuetype": {"id": "10003"},
                "parent": {"id": "10042"},
            })),
            Request::get("/rest/api/3/issue/ENG-14").query("fields", "parent"),
        ]
    );
}

#[test]
fn test_create_under_a_numeric_parent_still_catches_a_wrong_parent() {
    let fake = FakeJira::new();
    create_under(&fake, json!({"id": "10009", "key": "ENG-9"}));
    let message = err(call(
        "jira_create",
        json!({"summary": "Part", "parent": "10042"}),
        &ready(&fake),
    ));
    assert!(
        message.starts_with("Created ENG-14, but Jira shows its parent as ENG-9 instead of 10042."),
        "{message}"
    );
}

/// Script a link whose `from` reads back as `from_issue` both times, the
/// second time with `after` as its links.
fn script(fake: &FakeJira, from_path: &str, from_issue: Value, after: Value) {
    fake.on(Method::Get, TYPES).reply(200, link_types());
    fake.on(Method::Get, from_path).reply(200, from_issue);
    fake.on(Method::Post, LINK).respond(Response::new(201, ""));
    fake.on(Method::Get, from_path).reply(200, after);
}

#[test]
fn test_link_to_a_numeric_id_sends_the_id_and_confirms_by_it() {
    let fake = FakeJira::new();
    let new =
        json!({"id": "100", "type": blocks(), "outwardIssue": {"id": "10002", "key": "ENG-2"}});
    script(
        &fake,
        "/rest/api/3/issue/ENG-1",
        links(json!([])),
        links(json!([new])),
    );
    let reply = ok(call(
        "jira_link",
        json!({"from": "ENG-1", "relation": "blocks", "to": "10002"}),
        &ready(&fake),
    ));
    assert_eq!(reply, "Linked: ENG-1 blocks 10002 (confirmed on ENG-1).");
    assert_eq!(
        fake.requests()[2],
        Request::post(
            LINK,
            json!({"type": {"id": "1"}, "inwardIssue": {"key": "ENG-1"}, "outwardIssue": {"id": "10002"}}),
        )
    );
}

#[test]
fn test_link_from_a_numeric_id_reads_it_by_id() {
    let fake = FakeJira::new();
    let path = "/rest/api/3/issue/10001";
    let issue =
        |entries: Value| json!({"id": "10001", "key": "ENG-1", "fields": {"issuelinks": entries}});
    script(
        &fake,
        path,
        issue(json!([])),
        issue(json!([entry("100", blocks(), "inwardIssue", "ENG-2")])),
    );
    let reply = ok(call(
        "jira_link",
        json!({"from": "10001", "relation": "is blocked by", "to": "ENG-2"}),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        "Linked: 10001 is blocked by ENG-2 (confirmed on 10001)."
    );
    let read = Request::get(path).query("fields", "issuelinks");
    assert_eq!(fake.requests()[1], read);
    assert_eq!(
        fake.requests()[2].body.as_ref().unwrap()["outwardIssue"],
        json!({"id": "10001"})
    );
    assert_eq!(fake.requests()[3], read);
}

#[test]
fn test_linking_an_issue_to_itself_by_key_and_id_is_refused_before_the_post() {
    for (from, to, path) in [
        ("ENG-1", "10001", "/rest/api/3/issue/ENG-1"),
        ("10001", "eng-1", "/rest/api/3/issue/10001"),
    ] {
        let fake = FakeJira::new();
        fake.on(Method::Get, TYPES).reply(200, link_types());
        fake.on(Method::Get, path).reply(
            200,
            json!({"id": "10001", "key": "ENG-1", "fields": {"issuelinks": []}}),
        );
        let message = err(call(
            "jira_link",
            json!({"from": from, "relation": "blocks", "to": to}),
            &ready(&fake),
        ));
        assert_eq!(
            message,
            format!(
                "`from` ({from}) and `to` ({to}) are the same issue, ENG-1; Jira can't link \
                 an issue to itself"
            )
        );
        let read = Request::get(path).query("fields", "issuelinks");
        assert_eq!(fake.requests(), [Request::get(TYPES), read], "{from} {to}");
        fake.assert_done();
    }
}

#[test]
fn test_a_different_issue_is_not_mistaken_for_from() {
    // `to` is another issue's ID; `from` reads back with its own ID.
    let fake = FakeJira::new();
    let issue =
        |entries: Value| json!({"id": "10001", "key": "ENG-1", "fields": {"issuelinks": entries}});
    let new =
        json!({"id": "100", "type": blocks(), "outwardIssue": {"id": "10002", "key": "ENG-2"}});
    script(
        &fake,
        "/rest/api/3/issue/ENG-1",
        issue(json!([])),
        issue(json!([new])),
    );
    let reply = ok(call(
        "jira_link",
        json!({"from": "ENG-1", "relation": "blocks", "to": "10002"}),
        &ready(&fake),
    ));
    assert_eq!(reply, "Linked: ENG-1 blocks 10002 (confirmed on ENG-1).");
    assert_eq!(fake.requests().len(), 4);
    assert_eq!(fake.requests()[1], readback());
}

#[test]
fn test_issue_ref_shapes() {
    use crate::tools::args::issue_ref;
    assert_eq!(issue_ref("10042"), json!({"id": "10042"}));
    assert_eq!(issue_ref("ENG-7"), json!({"key": "ENG-7"}));
}
