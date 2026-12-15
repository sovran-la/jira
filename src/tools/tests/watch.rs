//! `jira_watch`: list, add and remove, with the read-back that confirms a
//! change and the no-op when there is nothing to change.

use super::{call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use serde_json::{Value, json};

const WATCHERS: &str = "/rest/api/3/issue/ENG-1/watchers";
const ME: &str = "5b10ac8d82e05b22cc7d4ef5";

fn user(id: &str, name: &str) -> Value {
    json!({"accountId": id, "displayName": name})
}

fn watchers(users: &[Value]) -> Value {
    json!({"watchCount": users.len(), "isWatching": false, "watchers": users})
}

fn myself(fake: &FakeJira) {
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(200, user(ME, "Ada Lovelace"));
}

fn read(fake: &FakeJira, users: &[Value]) {
    fake.on(Method::Get, WATCHERS).reply(200, watchers(users));
}

fn watch(fake: &FakeJira, args: Value) -> sml_mcps::CallToolResult {
    let mut args = args;
    args["key"] = json!("ENG-1");
    call("jira_watch", args, &ready(fake))
}

#[test]
fn test_list_names_everyone_with_their_account_ids() {
    let fake = FakeJira::new();
    read(&fake, &[user(ME, "Ada Lovelace"), user("b2", "Bob")]);
    let reply = ok(watch(&fake, json!({"action": "list"})));
    assert_eq!(
        reply,
        format!("ENG-1 has 2 watchers:\n- Ada Lovelace (account ID {ME})\n- Bob (account ID b2)")
    );
    assert_eq!(fake.requests(), [Request::get(WATCHERS)]);
}

#[test]
fn test_list_with_nobody_one_watcher_and_hidden_watchers() {
    let fake = FakeJira::new();
    read(&fake, &[]);
    assert_eq!(
        ok(watch(&fake, json!({"action": "LIST"}))),
        "Nobody is watching ENG-1."
    );

    let fake = FakeJira::new();
    read(&fake, &[user("b2", "Bob")]);
    assert_eq!(
        ok(watch(&fake, json!({"action": "list"}))),
        "ENG-1 has 1 watcher:\n- Bob (account ID b2)"
    );

    let fake = FakeJira::new();
    fake.on(Method::Get, WATCHERS).reply(
        200,
        json!({"watchCount": 3, "watchers": [user("b2", "Bob")]}),
    );
    assert_eq!(
        ok(watch(&fake, json!({"action": "list"}))),
        "ENG-1 has 3 watchers:\n- Bob (account ID b2)\n(2 more this account can't see.)"
    );
}

#[test]
fn test_list_raw_is_jiras_json() {
    let fake = FakeJira::new();
    read(&fake, &[user("b2", "Bob")]);
    let reply = ok(watch(&fake, json!({"action": "list", "raw": true})));
    assert_eq!(
        serde_json::from_str::<Value>(&reply).unwrap(),
        watchers(&[user("b2", "Bob")])
    );
}

#[test]
fn test_list_refuses_a_user() {
    let fake = FakeJira::new();
    let message = err(watch(&fake, json!({"action": "list", "user": "me"})));
    assert_eq!(
        message,
        "`user` is only for `add` and `remove`; `list` shows everyone"
    );
    assert_eq!(fake.requests(), []);
}

#[test]
fn test_add_defaults_to_me_and_confirms_by_reading_back() {
    let fake = FakeJira::new();
    myself(&fake);
    read(&fake, &[user("b2", "Bob")]);
    fake.on(Method::Post, WATCHERS)
        .respond(Response::new(204, ""));
    read(&fake, &[user("b2", "Bob"), user(ME, "Ada Lovelace")]);
    let reply = ok(watch(&fake, json!({"action": "add"})));
    assert_eq!(reply, "Ada Lovelace is now watching ENG-1 (confirmed).");
    assert_eq!(
        fake.requests(),
        [
            Request::get("/rest/api/3/myself"),
            Request::get(WATCHERS),
            Request::post(WATCHERS, json!(ME)),
            Request::get(WATCHERS),
        ]
    );
    fake.assert_done();
}

#[test]
fn test_add_someone_by_email_resolved_like_an_assignee() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search").reply(
        200,
        json!([{"accountId": "b2", "displayName": "Bob", "emailAddress": "bob@acme.com"}]),
    );
    read(&fake, &[]);
    fake.on(Method::Post, WATCHERS)
        .respond(Response::new(204, ""));
    read(&fake, &[user("b2", "Bob")]);
    let reply = ok(watch(
        &fake,
        json!({"action": "add", "user": "bob@acme.com"}),
    ));
    assert_eq!(reply, "Bob is now watching ENG-1 (confirmed).");
    assert_eq!(
        fake.requests()[0].query_value("query"),
        Some("bob@acme.com")
    );
    assert_eq!(fake.requests()[2], Request::post(WATCHERS, json!("b2")));
}

#[test]
fn test_an_ambiguous_user_lists_candidates_and_changes_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/user/search")
        .reply(200, json!([user("b1", "Bob"), user("b2", "Bob")]));
    let message = err(watch(&fake, json!({"action": "add", "user": "Bob"})));
    assert!(
        message.contains("matches more than one Jira user"),
        "{message}"
    );
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_adding_someone_already_watching_succeeds_without_a_write() {
    let fake = FakeJira::new();
    read(&fake, &[user(ME, "Ada Lovelace")]);
    let reply = ok(watch(&fake, json!({"action": "add", "user": ME})));
    assert_eq!(
        reply,
        format!("account ID {ME} is already watching ENG-1; nothing changed.")
    );
    assert_eq!(fake.requests(), [Request::get(WATCHERS)]);
}

#[test]
fn test_remove_sends_the_account_id_and_confirms() {
    let fake = FakeJira::new();
    myself(&fake);
    read(&fake, &[user(ME, "Ada Lovelace"), user("b2", "Bob")]);
    fake.on(Method::Delete, WATCHERS)
        .respond(Response::new(204, ""));
    read(&fake, &[user("b2", "Bob")]);
    let reply = ok(watch(&fake, json!({"action": "remove", "user": "me"})));
    assert_eq!(
        reply,
        "Ada Lovelace is no longer watching ENG-1 (confirmed)."
    );
    assert_eq!(
        fake.requests()[2],
        Request::delete(WATCHERS).query("accountId", ME)
    );
    fake.assert_done();
}

#[test]
fn test_removing_someone_not_watching_succeeds_without_a_write() {
    let fake = FakeJira::new();
    myself(&fake);
    read(&fake, &[user("b2", "Bob")]);
    let reply = ok(watch(&fake, json!({"action": "remove"})));
    assert_eq!(reply, "Ada Lovelace isn't watching ENG-1; nothing changed.");
    assert_eq!(fake.requests().len(), 2);
}

#[test]
fn test_a_read_back_that_disagrees_is_an_error() {
    let fake = FakeJira::new();
    myself(&fake);
    read(&fake, &[]);
    fake.on(Method::Post, WATCHERS)
        .respond(Response::new(204, ""));
    read(&fake, &[]);
    assert_eq!(
        err(watch(&fake, json!({"action": "add"}))),
        "Jira accepted adding Ada Lovelace as a watcher of ENG-1, but ENG-1's watchers don't \
         include them afterwards. Check ENG-1 in Jira."
    );

    let fake = FakeJira::new();
    myself(&fake);
    read(&fake, &[user(ME, "Ada Lovelace")]);
    fake.on(Method::Delete, WATCHERS)
        .respond(Response::new(204, ""));
    read(&fake, &[user(ME, "Ada Lovelace")]);
    assert_eq!(
        err(watch(&fake, json!({"action": "remove"}))),
        "Jira accepted removing Ada Lovelace from ENG-1's watchers, but they are still \
         listed afterwards. Check ENG-1 in Jira."
    );
}

#[test]
fn test_a_refused_write_is_reported_under_its_action() {
    let fake = FakeJira::new();
    myself(&fake);
    read(&fake, &[]);
    fake.on(Method::Post, WATCHERS)
        .reply(403, json!({"errorMessages": ["Watching is disabled"]}));
    let message = err(watch(&fake, json!({"action": "add"})));
    assert_eq!(
        message,
        "adding Ada Lovelace as a watcher of ENG-1: the account lacks permission for that \
         issue or project (Jira said: Watching is disabled)"
    );
    assert_eq!(
        fake.requests().len(),
        3,
        "no read-back after a refused write"
    );
}

#[test]
fn test_raw_add_returns_the_watchers_read_back() {
    let fake = FakeJira::new();
    myself(&fake);
    read(&fake, &[]);
    fake.on(Method::Post, WATCHERS)
        .respond(Response::new(204, ""));
    read(&fake, &[user(ME, "Ada Lovelace")]);
    let reply = ok(watch(&fake, json!({"action": "add", "raw": true})));
    assert_eq!(
        serde_json::from_str::<Value>(&reply).unwrap(),
        watchers(&[user(ME, "Ada Lovelace")])
    );
}

#[test]
fn test_an_unknown_action_or_bad_key_sends_nothing() {
    let fake = FakeJira::new();
    let message = err(watch(&fake, json!({"action": "follow"})));
    assert_eq!(
        message,
        "`action` must be `list`, `add` or `remove`, got \"follow\""
    );
    let message = err(call(
        "jira_watch",
        json!({"key": "ENG 1", "action": "list"}),
        &ready(&fake),
    ));
    assert!(message.contains("must be an issue key"), "{message}");
    assert_eq!(fake.requests(), []);
}
