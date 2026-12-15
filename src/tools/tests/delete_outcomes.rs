//! Every answer but a ticked `accept` deletes nothing: no DELETE is sent,
//! and the model has no argument that could stand in for the answer.

use super::confirmer::{Scripted, accept, accept_empty, cancel, decline, timeout, yes};
use super::delete::{ISSUE, delete, issue, read_request};
use super::{err, ok};
use crate::jira::Method;
use crate::jira::fake::FakeJira;
use crate::tools::DeleteTool;
use serde_json::json;
use sml_mcps::Tool;

fn asked_once(
    answer: sml_mcps::Result<sml_mcps::ElicitResult>,
) -> (FakeJira, sml_mcps::CallToolResult) {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue(0));
    let confirm = Scripted::answering(vec![answer]);
    let result = delete(&fake, json!({"key": "ENG-1"}), &confirm);
    assert_eq!(confirm.asked().len(), 1);
    (fake, result)
}

#[track_caller]
fn assert_nothing_deleted(fake: &FakeJira) {
    assert_eq!(fake.requests(), [read_request()]);
    assert!(fake.requests().iter().all(|r| r.method != Method::Delete));
    fake.assert_done();
}

#[test]
fn test_accept_without_a_tick_deletes_nothing() {
    for answer in [
        accept(json!({"confirm": false})),
        accept(json!({"confirm": "true"})),
        accept(json!({"confirm": 1})),
        accept(json!({"confirm": null})),
        accept(json!({})),
        accept(json!({"other": true})),
        accept_empty(),
    ] {
        let (fake, result) = asked_once(answer);
        assert_eq!(
            ok(result),
            "Nothing was deleted: the user didn't tick confirm. ENG-1 is unchanged."
        );
        assert_nothing_deleted(&fake);
    }
}

#[test]
fn test_decline_deletes_nothing() {
    // A declined form's content is ignored, even `confirm: true`.
    let (fake, result) = asked_once(Ok(decline()));
    assert_eq!(
        ok(result),
        "Nothing was deleted: the user declined. ENG-1 is unchanged."
    );
    assert_nothing_deleted(&fake);
}

#[test]
fn test_cancel_deletes_nothing() {
    let (fake, result) = asked_once(cancel());
    assert_eq!(
        ok(result),
        "Nothing was deleted: the user dismissed the confirmation. ENG-1 is unchanged."
    );
    assert_nothing_deleted(&fake);
}

#[test]
fn test_an_error_or_no_answer_deletes_nothing() {
    let (fake, result) = asked_once(timeout());
    assert_eq!(
        err(result),
        "Couldn't get the user's confirmation to delete ENG-1 (Timed out: no answer \
         within 120s), so nothing was deleted."
    );
    assert_nothing_deleted(&fake);
}

#[test]
fn test_only_accept_with_confirm_true_sends_the_delete() {
    let fake = FakeJira::new();
    super::delete::script(&fake, 0);
    ok(delete(
        &fake,
        json!({"key": "ENG-1"}),
        &Scripted::answering(vec![yes()]),
    ));
    let deletes = fake
        .requests()
        .iter()
        .filter(|r| r.method == Method::Delete)
        .count();
    assert_eq!(deletes, 1);
}

#[test]
fn test_there_is_no_confirm_argument_the_model_could_supply() {
    let fake = FakeJira::new();
    let message = err(delete(
        &fake,
        json!({"key": "ENG-1", "confirm": true}),
        &Scripted::unable(),
    ));
    assert!(message.contains("unknown field `confirm`"), "{message}");
    assert!(DeleteTool.schema()["properties"].get("confirm").is_none());
    assert_eq!(fake.requests(), []);
}

#[test]
fn test_the_tool_is_annotated_destructive() {
    let annotations = DeleteTool.annotations().expect("annotations");
    assert!(annotations.destructive_hint);
    assert!(!annotations.read_only_hint);
    let wire = DeleteTool.as_protocol_tool();
    assert_eq!(
        serde_json::to_value(wire).unwrap()["annotations"]["destructiveHint"],
        true
    );
}
