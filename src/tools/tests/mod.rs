//! Every tool against [`FakeJira`]: the requests it sends, what it says,
//! and its failure paths. Shared helpers live here.

mod args;
mod assignee;
mod attach;
mod attach_protect;
mod attach_protect_failures;
mod attach_protect_identity;
mod attach_protect_identity_tool;
mod attach_protect_links;
mod attach_protect_tool;
mod attach_read;
mod attach_special;
mod attachment;
mod attachment_delete;
mod comment;
pub(super) mod confirmer;
mod create;
mod create_errors;
mod create_parent;
mod delete;
mod delete_outcomes;
mod download;
mod due_date;
mod edit;
mod errors;
mod fields_create;
mod fields_edit;
mod files;
mod gate;
mod link;
mod link_observed;
mod link_readback;
mod numeric_ids;
mod reload;
mod search;
mod sign_in;
mod summary;
mod transition;
mod view;
mod view_extras;
mod watch;

use super::{
    AttachTool, AttachmentTool, CommentTool, CreateTool, DeleteTool, EditTool, LinkTool,
    SearchTool, TOOL_NAMES, TransitionTool, ViewTool, WatchTool,
};
use crate::config::Config;
use crate::jira::fake::FakeJira;
use crate::server::AppContext;
use confirmer::Scripted;
use serde_json::Value;
use sml_mcps::{CallToolResult, Content};

pub(super) const SITE: &str = "https://acme.atlassian.net";

pub(super) fn config() -> Config {
    Config {
        site: SITE.into(),
        email: "you@acme.com".into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into(), "OPS".into()],
        download_dir: None,
    }
}

/// A ready context over `fake`.
pub(super) fn ready(fake: &FakeJira) -> AppContext {
    AppContext::ready(config(), fake.client())
}

/// Call tool `name` directly, the way `execute` does.
pub(super) fn call(name: &str, args: Value, context: &AppContext) -> CallToolResult {
    match name {
        "jira_search" => SearchTool.call(args, context),
        "jira_view" => ViewTool.call(args, context),
        "jira_create" => CreateTool.call(args, context),
        "jira_edit" => EditTool.call(args, context),
        "jira_comment" => CommentTool.call(args, context),
        "jira_link" => LinkTool.call(args, context),
        "jira_transition" => TransitionTool.call(args, context),
        "jira_watch" => WatchTool.call(args, context),
        "jira_attach" => AttachTool.call(args, context),
        "jira_attachment" => AttachmentTool::default().call(args, context, &Scripted::declining()),
        "jira_delete" => DeleteTool.call(args, context, &Scripted::declining()),
        other => panic!("no tool {other}"),
    }
}

/// The single text block of `result`.
pub(super) fn text(result: &CallToolResult) -> String {
    match result.content.as_slice() {
        [Content::Text { text, .. }] => text.clone(),
        other => panic!("expected one text block, got {other:?}"),
    }
}

/// `result`'s text, asserting it isn't an error.
#[track_caller]
pub(super) fn ok(result: CallToolResult) -> String {
    let body = text(&result);
    assert!(!result.is_error, "unexpected error result: {body}");
    body
}

/// `result`'s text, asserting it is an error.
#[track_caller]
pub(super) fn err(result: CallToolResult) -> String {
    let body = text(&result);
    assert!(result.is_error, "expected an error result, got: {body}");
    body
}

/// Valid arguments for each tool, for tests that run them all.
pub(super) fn valid_args(name: &str) -> Value {
    use serde_json::json;
    match name {
        "jira_search" => json!({"jql": "project = ENG"}),
        "jira_view" => json!({"key": "ENG-1"}),
        "jira_create" => json!({"summary": "New"}),
        "jira_edit" => json!({"key": "ENG-1", "summary": "New"}),
        "jira_comment" => json!({"key": "ENG-1", "body": "Hi"}),
        "jira_link" => json!({"from": "ENG-1", "relation": "blocks", "to": "ENG-2"}),
        "jira_transition" => json!({"key": "ENG-1"}),
        "jira_watch" => json!({"key": "ENG-1", "action": "list"}),
        "jira_attach" => json!({"key": "ENG-1", "path": FIXTURE}),
        "jira_attachment" => json!({"key": "ENG-1", "action": "list"}),
        "jira_delete" => json!({"key": "ENG-1"}),
        other => panic!("no tool {other}"),
    }
}

/// A small file in the repository, for tests that only need some file to
/// attach; the fake never uploads it anywhere.
pub(super) const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/attach.txt");

#[test]
fn test_every_tool_name_is_callable() {
    for name in TOOL_NAMES {
        let _ = call(name, valid_args(name), &AppContext::not_set_up());
    }
}
