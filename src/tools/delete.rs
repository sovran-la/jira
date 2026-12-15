//! `jira_delete`: delete an issue, only once the user has confirmed it in
//! the client's own UI (see [`super::confirm`]), then read it back to check
//! it's gone.

use super::args::{self, schema};
use super::confirm::{self, Answer, Confirm};
use super::summary::{self, named};
use super::{Failure, Outcome, run};
use crate::jira::issues::{Issue, parse};
use crate::jira::{ErrorKind, Request};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolAnnotations, ToolEnv};

pub const NAME: &str = "jira_delete";

/// What the issue is read for before asking.
pub const DELETE_FIELDS: &str = "summary,issuetype,subtasks";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    key: String,
    include_subtasks: Option<bool>,
    raw: Option<bool>,
}

pub struct DeleteTool;

impl Tool<AppContext> for DeleteTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Delete a Jira issue. The user is asked to confirm in their MCP client's own \
         dialog, naming the issue; nothing is deleted unless they confirm there. A client \
         that can't show that dialog can't delete issues through this tool: say so and give \
         the user the link. An issue with sub-tasks is only deleted with \
         `include_subtasks: true`, which deletes them too."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "key": {"type": "string", "description": "The issue key, e.g. ENG-123."},
                "include_subtasks": {
                    "type": "boolean",
                    "default": false,
                    "description": "Also delete the issue's sub-tasks. Without it, an issue \
                                    that has sub-tasks is refused before the user is asked."
                }
            }),
            &["key"],
        )
    }

    fn annotations(&self) -> Option<ToolAnnotations> {
        Some(ToolAnnotations::destructive())
    }

    fn execute(
        &self,
        args: Value,
        context: &mut AppContext,
        env: &ToolEnv,
    ) -> Result<CallToolResult> {
        Ok(self.call(args, context, env))
    }
}

impl DeleteTool {
    pub fn call(&self, args: Value, context: &AppContext, confirm: &dyn Confirm) -> CallToolResult {
        run(NAME, args, context, |session, args| {
            delete(session, args, confirm)
        })
    }
}

/// The refusal for a client that can't confirm: nothing is read or sent.
pub fn cannot_confirm(site: &str, key: &str) -> String {
    format!(
        "This client can't show a confirmation, so sovran_jira won't delete issues from \
         it. Delete {key} in Jira: {}",
        summary::browse_url(site, key)
    )
}

fn delete(session: &Session, args: Args, confirm: &dyn Confirm) -> Outcome {
    let key = args::issue_key("key", &args.key)?;
    let site = &session.config.site;
    if !confirm.can_confirm() {
        return Ok(cannot_confirm(site, key));
    }
    let include = args.include_subtasks.unwrap_or(false);
    let action = format!("reading {key}");
    let value: Value = session.client.json(
        &action,
        &Request::get(format!("/rest/api/3/issue/{key}")).query("fields", DELETE_FIELDS),
    )?;
    let issue: Issue = parse(&action, &value)?;
    let found = issue.key.as_str();
    let subtasks = issue.fields.subtasks.len();
    if subtasks > 0 && !include {
        return Err(Failure::Message(format!(
            "{found} has {}, and Jira only deletes an issue with sub-tasks when they go \
             too. Nothing was deleted, and the user wasn't asked. To delete {found} and \
             {}, call again with include_subtasks: true; the user will be asked to confirm.",
            count(subtasks),
            if subtasks == 1 { "it" } else { "them" }
        )));
    }
    let what = describe(&issue, if include { subtasks } else { 0 });
    let question = format!("Delete {what}? This can't be undone.");
    match confirm::ask(confirm, &question, &format!("Delete {found}")) {
        Answer::Confirmed => {}
        Answer::NotConfirmed(why) => {
            return Ok(format!("Nothing was deleted: {why}. {found} is unchanged."));
        }
        Answer::Failed(why) => {
            return Err(Failure::Message(format!(
                "Couldn't get the user's confirmation to delete {found} ({why}), so nothing \
                 was deleted."
            )));
        }
    }

    let sent = session.client.send_ignoring_body(
        &format!("deleting {found}"),
        &Request::delete(format!("/rest/api/3/issue/{key}"))
            .query("deleteSubtasks", include.to_string()),
    );
    if let Err(err) = sent {
        return Err(match err.kind {
            ErrorKind::Forbidden { .. } => Failure::Message(format!(
                "{}: the account lacks the Delete Issues permission in {found}'s project, \
                 which many projects reserve for admins. Nothing was deleted.",
                err.action
            )),
            _ => Failure::Jira(err),
        });
    }
    confirm_gone(session, key, found)?;
    if args.raw.unwrap_or(false) {
        return Ok(summary::raw_no_content("the delete"));
    }
    Ok(format!(
        "Deleted {what} (confirmed: Jira no longer finds {found})."
    ))
}

/// Read `key` back: only a 404 confirms the delete.
fn confirm_gone(session: &Session, key: &str, found: &str) -> std::result::Result<(), Failure> {
    let read = session.client.send(
        &format!("reading {found} back to confirm it's gone"),
        &Request::get(format!("/rest/api/3/issue/{key}")).query("fields", "summary"),
    );
    match read {
        Err(err) if matches!(err.kind, ErrorKind::NotFound { .. }) => Ok(()),
        Err(err) => Err(Failure::Jira(err)),
        Ok(_) => Err(Failure::Message(format!(
            "Jira accepted the delete of {found}, but {found} is still there when read \
             back. Check {found} in Jira."
        ))),
    }
}

/// `ENG-123, 'Export button does nothing' (Bug)`, and `and its 2 sub-tasks`.
fn describe(issue: &Issue, subtasks: usize) -> String {
    let fields = &issue.fields;
    let mut text = format!(
        "{}, '{}' ({})",
        issue.key,
        fields.summary.as_deref().unwrap_or(""),
        named(fields.issuetype.as_ref())
    );
    if subtasks > 0 {
        text.push_str(&format!(", and its {}", count(subtasks)));
    }
    text
}

fn count(subtasks: usize) -> String {
    if subtasks == 1 {
        "1 sub-task".into()
    } else {
        format!("{subtasks} sub-tasks")
    }
}
