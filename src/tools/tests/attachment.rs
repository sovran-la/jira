//! `jira_attachment`'s list, its arguments, and the rule that an ID must be
//! one of the named issue's attachments. Downloads and deletes have their
//! own files.

use super::confirmer::Scripted;
use super::{config, err, ok};
use crate::config::Config;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use crate::server::AppContext;
use crate::tools::AttachmentTool;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Tool};
use std::path::Path;

pub(super) const ISSUE: &str = "/rest/api/3/issue/ENG-1";

/// ENG-1 with `report.pdf` (ID 10001, 2.1 MB) and `notes.txt` (ID 10002).
pub(super) fn issue() -> Value {
    with_attachments(json!([
        {"id": "10001", "filename": "report.pdf", "size": 2_202_010,
         "created": "2026-01-05T10:00:00.000+0000",
         "author": {"accountId": "a1", "displayName": "Ada Lovelace"}},
        {"id": 10002, "filename": "notes.txt", "size": 12},
    ]))
}

pub(super) fn with_attachments(attachments: Value) -> Value {
    json!({"id": "1", "key": "ENG-1", "fields": {"attachment": attachments}})
}

pub(super) fn list_request() -> Request {
    Request::get(ISSUE).query("fields", "attachment")
}

/// A context whose downloads go to `dir`.
pub(super) fn ready_in(fake: &FakeJira, dir: &Path) -> AppContext {
    let config = Config {
        download_dir: Some(dir.to_str().unwrap().into()),
        ..config()
    };
    AppContext::ready(config, fake.client())
}

pub(super) fn run(fake: &FakeJira, dir: &Path, args: Value, confirm: &Scripted) -> CallToolResult {
    AttachmentTool::default().call(args, &ready_in(fake, dir), confirm)
}

/// Run `args` with downloads in a scratch folder no test should reach.
fn run_plain(fake: &FakeJira, args: Value) -> CallToolResult {
    let dir = crate::config::test_dir::TestDir::new("attachment-args");
    run(fake, dir.path(), args, &Scripted::unable())
}

#[test]
fn test_list_names_size_id_date_and_author() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    let reply = ok(run_plain(&fake, json!({"key": "ENG-1", "action": "list"})));
    assert_eq!(
        reply,
        "ENG-1 has 2 attachments:\n\
         - report.pdf (2.1 MB, ID 10001), added 2026-01-05 10:00 by Ada Lovelace\n\
         - notes.txt (12 bytes, ID 10002)"
    );
    assert_eq!(fake.requests(), [list_request()]);
}

#[test]
fn test_list_of_one_and_of_none() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(
        200,
        with_attachments(json!([{"id": "1", "filename": "a.txt"}])),
    );
    let reply = ok(run_plain(&fake, json!({"key": "ENG-1", "action": "list"})));
    assert_eq!(
        reply,
        "ENG-1 has 1 attachment:\n- a.txt (size unknown, ID 1)"
    );

    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .reply(200, with_attachments(json!([])));
    let reply = ok(run_plain(&fake, json!({"key": "ENG-1", "action": "list"})));
    assert_eq!(reply, "ENG-1 has no attachments.");

    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .reply(200, json!({"key": "ENG-1", "fields": {}}));
    let reply = ok(run_plain(&fake, json!({"key": "ENG-1", "action": "list"})));
    assert_eq!(reply, "ENG-1 has no attachments.");
}

#[test]
fn test_list_raw_returns_jiras_json() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    let reply = ok(run_plain(
        &fake,
        json!({"key": "ENG-1", "action": "list", "raw": true}),
    ));
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap(), issue());
}

#[test]
fn test_the_action_is_case_insensitive() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE).reply(200, issue());
    ok(run_plain(&fake, json!({"key": "ENG-1", "action": "LIST"})));
}

#[test]
fn test_bad_arguments_send_nothing() {
    for (args, needle) in [
        (
            json!({"key": "ENG-1", "action": "list", "id": "10001"}),
            "`id` is only for `download` and `delete`",
        ),
        (
            json!({"key": "ENG-1", "action": "download"}),
            "`download` needs the attachment's `id`",
        ),
        (
            json!({"key": "ENG-1", "action": "delete", "id": " "}),
            "`delete` needs the attachment's `id`",
        ),
        (
            json!({"key": "ENG-1", "action": "open", "id": "1"}),
            "`action` must be `list`, `download` or `delete`, got \"open\"",
        ),
        (
            json!({"key": "ENG-1", "action": "download", "id": "../../secret"}),
            "`id` must be an attachment ID like 10001",
        ),
        (
            json!({"key": "ENG-1", "action": "delete", "id": "10001?x=1"}),
            "`id` must be an attachment ID like 10001",
        ),
        (
            json!({"key": "ENG-1", "action": "download", "id": 10001}),
            "invalid type: integer `10001`, expected a string",
        ),
        (json!({"key": "nope", "action": "list"}), "key"),
        (json!({"key": "ENG-1", "action": ""}), "action"),
    ] {
        let fake = FakeJira::new();
        let message = err(run_plain(&fake, args.clone()));
        assert!(message.contains(needle), "{args}: {message}");
        assert_eq!(fake.requests(), [], "{args}");
    }
}

#[test]
fn test_an_id_from_another_issue_is_refused_for_download_and_delete() {
    for action in ["download", "delete"] {
        let fake = FakeJira::new();
        fake.on(Method::Get, ISSUE).reply(200, issue());
        let confirm = Scripted::answering(vec![]);
        let dir = crate::config::test_dir::TestDir::new("attachment-other");
        let message = err(run(
            &fake,
            dir.path(),
            json!({"key": "ENG-1", "action": action, "id": "99999"}),
            &confirm,
        ));
        assert_eq!(
            message,
            "ENG-1 has no attachment with ID 99999, so nothing was done. ENG-1 has 2 \
             attachments:\n\
             - report.pdf (2.1 MB, ID 10001), added 2026-01-05 10:00 by Ada Lovelace\n\
             - notes.txt (12 bytes, ID 10002)",
            "{action}"
        );
        assert_eq!(fake.requests(), [list_request()], "{action}");
        assert_eq!(confirm.asked(), [], "{action}");
        assert!(
            crate::config::test_dir::TestDir::names_in(dir.path()).is_empty(),
            "{action}"
        );
    }
}

#[test]
fn test_the_tool_is_annotated_destructive() {
    let tool = AttachmentTool::default();
    let annotations = tool.annotations().expect("annotations");
    assert!(annotations.destructive_hint);
    assert_eq!(
        serde_json::to_value(tool.as_protocol_tool()).unwrap()["annotations"]["destructiveHint"],
        true
    );
}
