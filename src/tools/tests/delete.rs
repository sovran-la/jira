//! `jira_delete` before and after the question: the refusal without form
//! elicitation, the sub-task refusal, the question itself, the DELETE, the
//! read-back and the annotations.

use super::confirmer::{Scripted, yes};
use super::{SITE, err, ok, ready, text};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use crate::tools::DeleteTool;
use crate::tools::delete::DELETE_FIELDS;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Tool};

pub(super) const ISSUE: &str = "/rest/api/3/issue/ENG-1";

pub(super) fn issue(subtasks: usize) -> Value {
    let subtasks: Vec<Value> = (0..subtasks)
        .map(|n| json!({"id": n.to_string(), "key": format!("ENG-{}", n + 10)}))
        .collect();
    json!({"id": "10001", "key": "ENG-1", "fields": {
        "summary": "Export button does nothing on Safari",
        "issuetype": {"name": "Bug"},
        "subtasks": subtasks,
    }})
}

pub(super) fn read_request() -> Request {
    Request::get(ISSUE).query("fields", DELETE_FIELDS)
}

pub(super) fn delete_request(subtasks: bool) -> Request {
    Request::delete(ISSUE).query("deleteSubtasks", subtasks.to_string())
}

pub(super) fn read_back_request() -> Request {
    Request::get(ISSUE).query("fields", "summary")
}

/// The issue is read, then (if asked) deleted and found gone.
pub(super) fn script(fake: &FakeJira, subtasks: usize) {
    fake.on(Method::Get, ISSUE)
        .query("fields", DELETE_FIELDS)
        .reply(200, issue(subtasks));
    fake.on(Method::Delete, ISSUE)
        .respond(Response::new(204, ""));
    fake.on(Method::Get, ISSUE)
        .query("fields", "summary")
        .reply(404, json!({"errorMessages": ["Issue does not exist or you do not have permission to see it."]}));
}

pub(super) fn delete(fake: &FakeJira, args: Value, confirm: &Scripted) -> CallToolResult {
    DeleteTool.call(args, &ready(fake), confirm)
}

#[test]
fn test_without_form_elicitation_it_refuses_and_sends_nothing() {
    let fake = FakeJira::new();
    let confirm = Scripted::unable();
    let result = delete(
        &fake,
        json!({"key": "ENG-1", "include_subtasks": true}),
        &confirm,
    );
    assert!(!result.is_error, "an instruction to relay, not an error");
    assert_eq!(
        text(&result),
        format!(
            "This client can't show a confirmation, so sovran_jira won't delete issues from \
             it. Delete ENG-1 in Jira: {SITE}/browse/ENG-1"
        )
    );
    assert_eq!(fake.requests(), []);
    assert_eq!(confirm.asked(), []);
}

#[test]
fn test_accept_and_confirm_deletes_and_reads_back_a_404() {
    let fake = FakeJira::new();
    script(&fake, 0);
    let confirm = Scripted::answering(vec![yes()]);
    let reply = ok(delete(&fake, json!({"key": "ENG-1"}), &confirm));
    assert_eq!(
        reply,
        "Deleted ENG-1, 'Export button does nothing on Safari' (Bug) (confirmed: Jira no \
         longer finds ENG-1)."
    );
    assert_eq!(
        fake.requests(),
        [read_request(), delete_request(false), read_back_request()]
    );
    let asked = confirm.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        asked[0].0,
        "Delete ENG-1, 'Export button does nothing on Safari' (Bug)? This can't be undone."
    );
    assert_eq!(
        asked[0].1,
        json!({
            "type": "object",
            "properties": {"confirm": {
                "type": "boolean",
                "title": "Delete ENG-1",
                "description": "Tick to confirm. This can't be undone.",
                "default": false
            }},
            "required": ["confirm"]
        })
    );
    fake.assert_done();
}

#[test]
fn test_subtasks_without_include_are_refused_before_asking() {
    for (subtasks, said) in [(1, "has 1 sub-task"), (2, "has 2 sub-tasks")] {
        let fake = FakeJira::new();
        fake.on(Method::Get, ISSUE).reply(200, issue(subtasks));
        let confirm = Scripted::answering(vec![]);
        let message = err(delete(&fake, json!({"key": "ENG-1"}), &confirm));
        assert!(
            message.starts_with(&format!("ENG-1 {said}, and Jira only deletes")),
            "{message}"
        );
        assert!(
            message.contains("Nothing was deleted, and the user wasn't asked."),
            "{message}"
        );
        assert!(message.contains("include_subtasks: true"), "{message}");
        assert_eq!(fake.requests(), [read_request()]);
        assert_eq!(confirm.asked(), []);
    }
}

#[test]
fn test_include_subtasks_names_them_in_the_question_and_the_delete() {
    let fake = FakeJira::new();
    script(&fake, 2);
    let confirm = Scripted::answering(vec![yes()]);
    let reply = ok(delete(
        &fake,
        json!({"key": "ENG-1", "include_subtasks": true}),
        &confirm,
    ));
    assert_eq!(
        confirm.asked()[0].0,
        "Delete ENG-1, 'Export button does nothing on Safari' (Bug), and its 2 sub-tasks? \
         This can't be undone."
    );
    assert_eq!(
        fake.requests(),
        [read_request(), delete_request(true), read_back_request()]
    );
    assert!(
        reply.starts_with(
            "Deleted ENG-1, 'Export button does nothing on Safari' (Bug), and its 2 sub-tasks"
        ),
        "{reply}"
    );
}

#[test]
fn test_include_subtasks_without_any_reads_like_a_plain_delete() {
    let fake = FakeJira::new();
    script(&fake, 0);
    let confirm = Scripted::answering(vec![yes()]);
    ok(delete(
        &fake,
        json!({"key": "ENG-1", "include_subtasks": true}),
        &confirm,
    ));
    assert!(!confirm.asked()[0].0.contains("sub-task"));
    assert_eq!(fake.requests()[1], delete_request(true));
}

#[test]
fn test_a_numeric_id_is_named_by_the_key_jira_returns() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/10001")
        .reply(200, issue(0));
    fake.on(Method::Delete, "/rest/api/3/issue/10001")
        .respond(Response::new(204, ""));
    fake.on(Method::Get, "/rest/api/3/issue/10001")
        .reply(404, json!({}));
    let confirm = Scripted::answering(vec![yes()]);
    ok(delete(&fake, json!({"key": "10001"}), &confirm));
    assert!(
        confirm.asked()[0].0.starts_with("Delete ENG-1, "),
        "{:?}",
        confirm.asked()
    );
}

#[test]
fn test_a_read_back_that_still_finds_the_issue_is_a_failure() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .query("fields", DELETE_FIELDS)
        .reply(200, issue(0));
    fake.on(Method::Delete, ISSUE)
        .respond(Response::new(204, ""));
    fake.on(Method::Get, ISSUE)
        .query("fields", "summary")
        .reply(200, issue(0));
    let message = err(delete(
        &fake,
        json!({"key": "ENG-1"}),
        &Scripted::answering(vec![yes()]),
    ));
    assert_eq!(
        message,
        "Jira accepted the delete of ENG-1, but ENG-1 is still there when read back. Check \
         ENG-1 in Jira."
    );
}

#[test]
fn test_a_read_back_that_fails_otherwise_is_reported_not_called_success() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .query("fields", DELETE_FIELDS)
        .reply(200, issue(0));
    fake.on(Method::Delete, ISSUE)
        .respond(Response::new(204, ""));
    fake.on(Method::Get, ISSUE)
        .query("fields", "summary")
        .reply(500, json!({"errorMessages": ["Oops"]}));
    let message = err(delete(
        &fake,
        json!({"key": "ENG-1"}),
        &Scripted::answering(vec![yes()]),
    ));
    assert_eq!(
        message,
        "reading ENG-1 back to confirm it's gone: Jira returned 500: Oops"
    );
}

#[test]
fn test_a_403_on_the_delete_names_the_delete_issues_permission() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue(0));
    fake.on(Method::Delete, ISSUE)
        .reply(403, json!({"errorMessages": ["No permission"]}));
    let message = err(delete(
        &fake,
        json!({"key": "ENG-1"}),
        &Scripted::answering(vec![yes()]),
    ));
    assert_eq!(
        message,
        "deleting ENG-1: the account lacks the Delete Issues permission in ENG-1's project, \
         which many projects reserve for admins. Nothing was deleted."
    );
    assert_eq!(
        fake.requests().len(),
        2,
        "no read-back after a refused delete"
    );
}

#[test]
fn test_other_delete_errors_are_reported_as_jira_said() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue(0));
    fake.on(Method::Delete, ISSUE)
        .reply(400, json!({"errorMessages": ["The issue has sub-tasks"]}));
    let message = err(delete(
        &fake,
        json!({"key": "ENG-1"}),
        &Scripted::answering(vec![yes()]),
    ));
    assert_eq!(
        message,
        "deleting ENG-1: Jira returned 400: The issue has sub-tasks"
    );
}

#[test]
fn test_raw_after_a_delete_says_there_was_no_content() {
    let fake = FakeJira::new();
    script(&fake, 0);
    let reply = ok(delete(
        &fake,
        json!({"key": "ENG-1", "raw": true}),
        &Scripted::answering(vec![yes()]),
    ));
    assert_eq!(
        reply,
        "Jira answered the delete with no content (a 2xx with an empty body)."
    );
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
