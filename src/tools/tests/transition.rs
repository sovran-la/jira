use super::{call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use serde_json::{Value, json};

const PATH: &str = "/rest/api/3/issue/ENG-1/transitions";

fn transitions() -> Value {
    json!({"transitions": [
        {"id": "11", "name": "Start Progress", "to": {"name": "In Progress"}},
        {"id": "21", "name": "Done", "to": {"name": "Done"}},
        {"id": "31", "name": "Close", "to": {"name": "Done"}},
        {"id": "41", "name": "Reopen", "to": {"name": "To Do"}},
    ]})
}

const LISTING: &str = "Transitions available for ENG-1:\n\
- Start Progress -> In Progress\n\
- Done -> Done\n\
- Close -> Done\n\
- Reopen -> To Do";

#[test]
fn test_without_to_lists_the_transitions() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(200, transitions());
    let reply = ok(call(
        "jira_transition",
        json!({"key": "ENG-1"}),
        &ready(&fake),
    ));
    assert_eq!(fake.requests(), [Request::get(PATH)]);
    assert_eq!(reply, LISTING);
}

#[test]
fn test_blank_to_also_lists() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(200, transitions());
    assert_eq!(
        ok(call(
            "jira_transition",
            json!({"key": "ENG-1", "to": " "}),
            &ready(&fake)
        )),
        LISTING
    );
}

#[test]
fn test_no_transitions_says_so() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH)
        .reply(200, json!({"transitions": []}));
    let reply = ok(call(
        "jira_transition",
        json!({"key": "ENG-1"}),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        "No transitions are available for ENG-1 from its current status."
    );
}

/// Transition with `to`, expecting transition `id` to be posted.
fn moves(to: &str, id: &str) -> String {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(200, transitions());
    fake.on(Method::Post, PATH).respond(Response::new(204, ""));
    let reply = ok(call(
        "jira_transition",
        json!({"key": "ENG-1", "to": to}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [
            Request::get(PATH),
            Request::post(PATH, json!({"transition": {"id": id}}))
        ],
        "{to}"
    );
    reply
}

#[test]
fn test_to_matches_a_transition_name_in_any_case() {
    assert_eq!(
        moves("start progress", "11"),
        "ENG-1 moved to In Progress (transition \"Start Progress\")."
    );
    assert_eq!(
        moves(" CLOSE ", "31"),
        "ENG-1 moved to Done (transition \"Close\")."
    );
}

#[test]
fn test_to_matches_a_target_status() {
    assert_eq!(
        moves("in progress", "11"),
        "ENG-1 moved to In Progress (transition \"Start Progress\")."
    );
    assert_eq!(
        moves("To Do", "41"),
        "ENG-1 moved to To Do (transition \"Reopen\")."
    );
}

#[test]
fn test_a_transition_name_wins_over_statuses_it_shares() {
    // "Done" is a transition name once and a target status twice.
    assert_eq!(
        moves("done", "21"),
        "ENG-1 moved to Done (transition \"Done\")."
    );
}

#[test]
fn test_no_match_lists_instead_of_guessing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(200, transitions());
    let message = err(call(
        "jira_transition",
        json!({"key": "ENG-1", "to": "Shipped"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        format!("No transition or status matches \"Shipped\". {LISTING}")
    );
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_ambiguous_status_lists_instead_of_guessing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(
        200,
        json!({"transitions": [
            {"id": "21", "name": "Resolve", "to": {"name": "Done"}},
            {"id": "31", "name": "Close", "to": {"name": "Done"}},
        ]}),
    );
    let message = err(call(
        "jira_transition",
        json!({"key": "ENG-1", "to": "done"}),
        &ready(&fake),
    ));
    assert!(
        message.starts_with("\"done\" matches more than one transition"),
        "{message}"
    );
    assert!(
        message.contains("- Resolve -> Done\n- Close -> Done"),
        "{message}"
    );
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_raw_lists_jiras_json_or_says_no_content() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(200, transitions());
    let reply = ok(call(
        "jira_transition",
        json!({"key": "ENG-1", "raw": true}),
        &ready(&fake),
    ));
    assert_eq!(
        serde_json::from_str::<Value>(&reply).unwrap(),
        transitions()
    );

    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(200, transitions());
    fake.on(Method::Post, PATH).respond(Response::new(204, ""));
    let reply = ok(call(
        "jira_transition",
        json!({"key": "ENG-1", "to": "Done", "raw": true}),
        &ready(&fake),
    ));
    assert_eq!(
        reply,
        "Jira answered the transition with no content (a 2xx with an empty body)."
    );
}

#[test]
fn test_post_failure_names_the_target() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).reply(200, transitions());
    fake.on(Method::Post, PATH).reply(
        400,
        json!({"errors": {"resolution": "Resolution is required."}}),
    );
    let message = err(call(
        "jira_transition",
        json!({"key": "ENG-1", "to": "Done"}),
        &ready(&fake),
    ));
    assert_eq!(
        message,
        "moving ENG-1 to Done: Jira returned 400: resolution: Resolution is required."
    );
}

#[test]
fn test_a_reply_in_the_wrong_shape_is_a_decode_error() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1/transitions")
        .reply(200, json!({"transitions": "nope"}));
    let message = err(call(
        "jira_transition",
        json!({"key": "ENG-1"}),
        &ready(&fake),
    ));
    assert!(
        message.starts_with(
            "listing ENG-1's transitions: Jira's response wasn't in the expected shape"
        ),
        "{message}"
    );
}
