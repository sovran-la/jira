//! `jira_link`'s read-back judges only the link the call added: `from`'s
//! links are read before the POST, and an entry already there neither
//! confirms a new link nor hides a backwards one.

use super::link::{
    LINK, TYPES, blocks, entry, link, link_types, links, post, readback, script_from,
};
use super::{call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use serde_json::json;

#[test]
fn test_a_new_backwards_link_is_reported_even_with_the_right_one_already_there() {
    let fake = FakeJira::new();
    let correct = entry("100", blocks(), "outwardIssue", "ENG-2");
    script_from(
        &fake,
        links(json!([correct.clone()])),
        links(json!([
            correct,
            entry("101", blocks(), "inwardIssue", "ENG-2")
        ])),
    );
    let message = err(call("jira_link", link("blocks"), &ready(&fake)));
    assert!(
        message.starts_with(
            "Jira recorded the link backwards: ENG-1 shows \"ENG-1 is blocked by ENG-2\""
        ),
        "{message}"
    );
    // One read before, one after; nothing more.
    assert_eq!(
        fake.requests(),
        [
            Request::get(TYPES),
            readback(),
            post("1", "ENG-1", "ENG-2"),
            readback()
        ]
    );
    fake.assert_done();
}

#[test]
fn test_the_right_link_already_there_and_nothing_added_says_already_linked() {
    let fake = FakeJira::new();
    let correct = entry("100", blocks(), "outwardIssue", "ENG-2");
    let unrelated = entry("102", blocks(), "outwardIssue", "ENG-3");
    script_from(
        &fake,
        links(json!([correct.clone()])),
        links(json!([correct, unrelated])),
    );
    let reply = ok(call("jira_link", link("blocks"), &ready(&fake)));
    assert_eq!(
        reply,
        "Already linked: ENG-1 blocks ENG-2. ENG-1 showed this link before the call, and \
         Jira added no second one."
    );
}

#[test]
fn test_only_a_backwards_link_already_there_and_nothing_added_is_not_confirmed() {
    let fake = FakeJira::new();
    let backwards = entry("100", blocks(), "inwardIssue", "ENG-2");
    script_from(
        &fake,
        links(json!([backwards.clone()])),
        links(json!([backwards])),
    );
    let message = err(call("jira_link", link("blocks"), &ready(&fake)));
    assert!(
        message.starts_with("Jira accepted the link, but ENG-1 shows no new \"Blocks\" link"),
        "{message}"
    );
}

#[test]
fn test_a_new_right_link_next_to_an_old_backwards_one_is_confirmed() {
    let fake = FakeJira::new();
    let backwards = entry("100", blocks(), "inwardIssue", "ENG-2");
    script_from(
        &fake,
        links(json!([backwards.clone()])),
        links(json!([
            backwards,
            entry("101", blocks(), "outwardIssue", "ENG-2")
        ])),
    );
    let reply = ok(call("jira_link", link("blocks"), &ready(&fake)));
    assert_eq!(reply, "Linked: ENG-1 blocks ENG-2 (confirmed on ENG-1).");
}

#[test]
fn test_an_entry_without_an_id_neither_confirms_nor_counts_as_already_there() {
    let fake = FakeJira::new();
    let no_id = json!({"type": blocks(), "outwardIssue": {"key": "ENG-2"}});
    script_from(&fake, links(json!([])), links(json!([no_id])));
    let message = err(call("jira_link", link("blocks"), &ready(&fake)));
    assert!(
        message.contains("shows no new \"Blocks\" link"),
        "{message}"
    );
}

#[test]
fn test_a_failed_read_before_links_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, TYPES).reply(200, link_types());
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(404, json!({"errorMessages": ["Issue does not exist"]}));
    let message = err(call("jira_link", link("blocks"), &ready(&fake)));
    assert_eq!(
        message,
        "reading ENG-1's links before linking: Issue does not exist"
    );
    assert_eq!(fake.requests(), [Request::get(TYPES), readback()]);
    assert!(fake.requests().iter().all(|r| r.path != LINK));
}
