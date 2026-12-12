use super::{call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use serde_json::{Value, json};

pub(super) const TYPES: &str = "/rest/api/3/issueLinkType";
pub(super) const LINK: &str = "/rest/api/3/issueLink";

pub(super) fn link_types() -> Value {
    json!({"issueLinkTypes": [
        {"id": "1", "name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
        {"id": "2", "name": "Relates", "inward": "relates to", "outward": "relates to"},
        {"id": "3", "name": "Duplicate", "inward": "is duplicated by", "outward": "duplicates"},
    ]})
}

pub(super) fn blocks() -> Value {
    json!({"id": "1", "name": "Blocks", "inward": "is blocked by", "outward": "blocks"})
}

/// `ENG-1` with `entries` as its links.
pub(super) fn links(entries: Value) -> Value {
    json!({"key": "ENG-1", "fields": {"issuelinks": entries}})
}

/// One link entry, `id`, of `link_type`, with `field` set to `other`.
pub(super) fn entry(id: &str, link_type: Value, field: &str, other: &str) -> Value {
    json!({"id": id, "type": link_type, field: {"key": other}})
}

/// `ENG-1`'s links after the POST: one new entry with `field` set to `other`.
fn links_with(link_type: Value, field: &str, other: &str) -> Value {
    links(json!([entry("100", link_type, field, other)]))
}

/// Script the four calls of a link: the types, `ENG-1`'s links `before`,
/// the POST, and `ENG-1`'s links `after`.
pub(super) fn script_from(fake: &FakeJira, before: Value, after: Value) {
    fake.on(Method::Get, TYPES).reply(200, link_types());
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, before);
    fake.on(Method::Post, LINK).respond(Response::new(201, ""));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, after);
}

/// [`script_from`] with no links before.
fn script(fake: &FakeJira, after: Value) {
    script_from(fake, links(json!([])), after);
}

pub(super) fn post(type_id: &str, inward: &str, outward: &str) -> Request {
    Request::post(
        LINK,
        json!({"type": {"id": type_id}, "inwardIssue": {"key": inward}, "outwardIssue": {"key": outward}}),
    )
}

pub(super) fn readback() -> Request {
    Request::get("/rest/api/3/issue/ENG-1").query("fields", "issuelinks")
}

pub(super) fn link(relation: &str) -> Value {
    json!({"from": "ENG-1", "relation": relation, "to": "ENG-2"})
}

#[test]
fn test_outward_phrase_puts_from_inward_and_confirms() {
    let fake = FakeJira::new();
    script(&fake, links_with(blocks(), "outwardIssue", "ENG-2"));
    let reply = ok(call("jira_link", link("Blocks"), &ready(&fake)));
    assert_eq!(
        fake.requests(),
        [
            Request::get(TYPES),
            readback(),
            post("1", "ENG-1", "ENG-2"),
            readback()
        ]
    );
    assert_eq!(reply, "Linked: ENG-1 blocks ENG-2 (confirmed on ENG-1).");
}

#[test]
fn test_inward_phrase_puts_from_outward_and_confirms() {
    let fake = FakeJira::new();
    script(&fake, links_with(blocks(), "inwardIssue", "ENG-2"));
    let reply = ok(call("jira_link", link(" is BLOCKED by "), &ready(&fake)));
    assert_eq!(
        fake.requests(),
        [
            Request::get(TYPES),
            readback(),
            post("1", "ENG-2", "ENG-1"),
            readback()
        ]
    );
    assert_eq!(
        reply,
        "Linked: ENG-1 is blocked by ENG-2 (confirmed on ENG-1)."
    );
}

#[test]
fn test_symmetric_phrase_is_confirmed_either_way() {
    let relates =
        json!({"id": "2", "name": "Relates", "inward": "relates to", "outward": "relates to"});
    for field in ["outwardIssue", "inwardIssue"] {
        let fake = FakeJira::new();
        script(&fake, links_with(relates.clone(), field, "ENG-2"));
        let reply = ok(call("jira_link", link("relates to"), &ready(&fake)));
        assert_eq!(
            reply, "Linked: ENG-1 relates to ENG-2 (confirmed on ENG-1).",
            "{field}"
        );
    }
}

#[test]
fn test_backwards_link_is_reported_not_claimed() {
    let fake = FakeJira::new();
    script(&fake, links_with(blocks(), "inwardIssue", "ENG-2"));
    let message = err(call("jira_link", link("blocks"), &ready(&fake)));
    assert!(
        message.starts_with(
            "Jira recorded the link backwards: ENG-1 shows \"ENG-1 is blocked by ENG-2\", \
             not \"ENG-1 blocks ENG-2\"."
        ),
        "{message}"
    );
}

#[test]
fn test_missing_link_is_reported() {
    for after in [
        json!({"key": "ENG-1", "fields": {"issuelinks": []}}),
        // Right direction, wrong other issue.
        links_with(blocks(), "outwardIssue", "ENG-3"),
        // Right other issue, another type.
        links_with(
            json!({"id": "3", "name": "Duplicate", "inward": "is duplicated by", "outward": "duplicates"}),
            "outwardIssue",
            "ENG-2",
        ),
    ] {
        let fake = FakeJira::new();
        script(&fake, after.clone());
        let message = err(call("jira_link", link("blocks"), &ready(&fake)));
        assert!(
            message.starts_with(
                "Jira accepted the link, but ENG-1 shows no new \"Blocks\" link to ENG-2"
            ),
            "{after}: {message}"
        );
    }
}

#[test]
fn test_unknown_relation_lists_every_phrase_and_links_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, TYPES).reply(200, link_types());
    let message = err(call("jira_link", link("causes"), &ready(&fake)));
    assert!(
        message.contains("no link type has the phrase \"causes\""),
        "{message}"
    );
    assert!(
        message.contains("- \"duplicates\" / \"is duplicated by\" (Duplicate)"),
        "{message}"
    );
    assert_eq!(fake.requests(), [Request::get(TYPES)]);
}

#[test]
fn test_ambiguous_relation_lists_the_types_and_links_nothing() {
    let fake = FakeJira::new();
    let mut types = link_types();
    types["issueLinkTypes"].as_array_mut().unwrap().push(
        json!({"id": "9", "name": "Blocker", "inward": "is blocked by", "outward": "blocks"}),
    );
    fake.on(Method::Get, TYPES).reply(200, types);
    let message = err(call("jira_link", link("blocks"), &ready(&fake)));
    assert!(
        message.contains("matches more than one link type"),
        "{message}"
    );
    assert!(
        message.contains("(Blocks)") && message.contains("(Blocker)"),
        "{message}"
    );
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_linking_an_issue_to_itself_is_refused() {
    let fake = FakeJira::new();
    let message = err(call(
        "jira_link",
        json!({"from": "ENG-1", "relation": "blocks", "to": "eng-1"}),
        &ready(&fake),
    ));
    assert!(message.contains("same issue"), "{message}");
    assert!(fake.requests().is_empty());
}

#[test]
fn test_post_failure_is_reported_with_the_sentence() {
    let fake = FakeJira::new();
    fake.on(Method::Get, TYPES).reply(200, link_types());
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, links(json!([])));
    fake.on(Method::Post, LINK)
        .reply(404, json!({"errorMessages": ["No issue ENG-2"]}));
    let message = err(call("jira_link", link("blocks"), &ready(&fake)));
    assert_eq!(message, "linking ENG-1 blocks ENG-2: No issue ENG-2");
}

#[test]
fn test_raw_returns_the_read_back() {
    let fake = FakeJira::new();
    let after = links_with(blocks(), "outwardIssue", "ENG-2");
    script(&fake, after.clone());
    let mut args = link("blocks");
    args["raw"] = json!(true);
    let reply = ok(call("jira_link", args, &ready(&fake)));
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap(), after);
}

#[test]
fn test_type_without_an_id_is_sent_by_name() {
    let fake = FakeJira::new();
    fake.on(Method::Get, TYPES).reply(
        200,
        json!({"issueLinkTypes": [{"name": "Blocks", "inward": "is blocked by", "outward": "blocks"}]}),
    );
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, links(json!([])));
    fake.on(Method::Post, LINK).respond(Response::new(201, ""));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1").reply(
        200,
        links_with(
            json!({"name": "Blocks", "inward": "is blocked by", "outward": "blocks"}),
            "outwardIssue",
            "ENG-2",
        ),
    );
    ok(call("jira_link", link("blocks"), &ready(&fake)));
    assert_eq!(
        fake.requests()[2].body.as_ref().unwrap()["type"],
        json!({"name": "Blocks"})
    );
}
