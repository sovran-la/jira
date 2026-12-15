//! `jira_attachment` deletes: confirmed by the user exactly like
//! `jira_delete`, refused without form elicitation, and read back.

use super::attachment::{ISSUE, issue, list_request, run, with_attachments};
use super::confirmer::{Scripted, accept, cancel, decline, timeout, yes};
use super::{SITE, err, ok, text};
use crate::config::test_dir::TestDir;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use serde_json::json;
use sml_mcps::CallToolResult;

const ATTACHMENT: &str = "/rest/api/3/attachment/10001";

fn delete(fake: &FakeJira, confirm: &Scripted) -> CallToolResult {
    let dir = TestDir::new("attachment-delete");
    run(
        fake,
        dir.path(),
        json!({"key": "ENG-1", "action": "delete", "id": "10001"}),
        confirm,
    )
}

/// After the delete, only notes.txt is left.
fn after() -> serde_json::Value {
    with_attachments(json!([{"id": "10002", "filename": "notes.txt", "size": 12}]))
}

#[test]
fn test_without_form_elicitation_it_refuses_and_sends_nothing() {
    let fake = FakeJira::new();
    let confirm = Scripted::unable();
    let result = delete(&fake, &confirm);
    assert!(!result.is_error, "an instruction to relay");
    assert_eq!(
        text(&result),
        format!(
            "This client can't show a confirmation, so sovran_jira won't delete attachments \
             from it. Delete it in Jira: {SITE}/browse/ENG-1"
        )
    );
    assert_eq!(fake.requests(), []);
}

#[test]
fn test_confirmed_delete_asks_by_name_and_size_and_reads_back() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    fake.on(Method::Delete, ATTACHMENT)
        .respond(Response::new(204, ""));
    fake.on(Method::Get, ISSUE).reply(200, after());
    let confirm = Scripted::answering(vec![yes()]);
    let reply = ok(delete(&fake, &confirm));
    assert_eq!(
        reply,
        "Deleted report.pdf (2.1 MB) from ENG-1 (confirmed: no longer listed)."
    );
    let asked = confirm.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        asked[0].0,
        "Delete report.pdf (2.1 MB) from ENG-1? This can't be undone."
    );
    assert_eq!(
        asked[0].1["properties"]["confirm"]["title"],
        "Delete report.pdf"
    );
    assert_eq!(asked[0].1["required"], json!(["confirm"]));
    assert_eq!(
        fake.requests(),
        [list_request(), Request::delete(ATTACHMENT), list_request()]
    );
    fake.assert_done();
}

#[test]
fn test_every_answer_but_a_ticked_accept_deletes_nothing() {
    for (answer, said) in [
        (
            Ok(decline()),
            "Nothing was deleted: the user declined. report.pdf is still on ENG-1.",
        ),
        (
            cancel(),
            "Nothing was deleted: the user dismissed the confirmation. report.pdf is still \
             on ENG-1.",
        ),
        (
            accept(json!({"confirm": false})),
            "Nothing was deleted: the user didn't tick confirm. report.pdf is still on ENG-1.",
        ),
        (
            accept(json!({})),
            "Nothing was deleted: the user didn't tick confirm. report.pdf is still on ENG-1.",
        ),
    ] {
        let fake = FakeJira::new();
        fake.on(Method::Get, ISSUE).reply(200, issue());
        let reply = ok(delete(&fake, &Scripted::answering(vec![answer])));
        assert_eq!(reply, said);
        assert_eq!(fake.requests(), [list_request()]);
    }
}

#[test]
fn test_a_failed_elicitation_is_an_error_and_deletes_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    let message = err(delete(&fake, &Scripted::answering(vec![timeout()])));
    assert!(
        message.starts_with("Couldn't get the user's confirmation to delete report.pdf ("),
        "{message}"
    );
    assert!(message.ends_with("), so nothing was deleted."), "{message}");
    assert_eq!(fake.requests(), [list_request()]);
}

#[test]
fn test_an_attachment_still_listed_after_the_delete_is_a_failure() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    fake.on(Method::Delete, ATTACHMENT)
        .respond(Response::new(204, ""));
    fake.on(Method::Get, ISSUE).reply(200, issue());
    let message = err(delete(&fake, &Scripted::answering(vec![yes()])));
    assert_eq!(
        message,
        "Jira accepted deleting report.pdf, but ENG-1 still lists it (ID 10001). Check ENG-1 \
         in Jira."
    );
}

#[test]
fn test_a_failed_read_back_is_reported() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    fake.on(Method::Delete, ATTACHMENT)
        .respond(Response::new(204, ""));
    fake.on(Method::Get, ISSUE)
        .reply(500, json!({"errorMessages": ["Oops"]}));
    let message = err(delete(&fake, &Scripted::answering(vec![yes()])));
    assert_eq!(
        message,
        "reading ENG-1's attachments to confirm the delete: Jira returned 500: Oops"
    );
}

#[test]
fn test_a_403_names_the_attachment_permissions() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    fake.on(Method::Delete, ATTACHMENT)
        .reply(403, json!({"errorMessages": ["No"]}));
    let message = err(delete(&fake, &Scripted::answering(vec![yes()])));
    assert_eq!(
        message,
        "deleting report.pdf from ENG-1: the account lacks permission to delete this \
         attachment (Jira's Delete Own Attachments or Delete All Attachments). Nothing was \
         deleted."
    );
    assert_eq!(fake.requests().len(), 2, "no read-back after a refusal");
}

#[test]
fn test_other_delete_errors_are_jiras() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    fake.on(Method::Delete, ATTACHMENT)
        .reply(404, json!({"errorMessages": ["Attachment not found"]}));
    let message = err(delete(&fake, &Scripted::answering(vec![yes()])));
    assert_eq!(
        message,
        "deleting report.pdf from ENG-1: Attachment not found"
    );
}

#[test]
fn test_raw_after_a_delete_returns_the_list_read_back() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    fake.on(Method::Delete, ATTACHMENT)
        .respond(Response::new(204, ""));
    fake.on(Method::Get, ISSUE).reply(200, after());
    let dir = TestDir::new("attachment-delete-raw");
    let reply = ok(run(
        &fake,
        dir.path(),
        json!({"key": "ENG-1", "action": "delete", "id": "10001", "raw": true}),
        &Scripted::answering(vec![yes()]),
    ));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&reply).unwrap(),
        after()
    );
}

#[test]
fn test_there_is_no_confirm_argument_the_model_could_supply() {
    let fake = FakeJira::new();
    let dir = TestDir::new("attachment-delete-arg");
    let message = err(run(
        &fake,
        dir.path(),
        json!({"key": "ENG-1", "action": "delete", "id": "10001", "confirm": true}),
        &Scripted::unable(),
    ));
    assert!(message.contains("unknown field `confirm`"), "{message}");
    assert_eq!(fake.requests(), []);
}
