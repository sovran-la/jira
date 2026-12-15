//! `jira_attachment`: list an issue's attachments, download one into the
//! configured folder (see [`super::download`]), or delete one. A delete
//! follows `jira_delete`'s rule exactly: the user confirms in the client's
//! own dialog, there is no fallback, and the list is read back afterwards.

use super::args::{self, schema};
use super::confirm::{self, Answer, Confirm};
use super::download::{self, Limits, MAX_DOWNLOAD};
use super::summary::{self, person};
use super::{Failure, Outcome, run};
use crate::jira::attachments::Attachment;
use crate::jira::issues::{Issue, parse};
use crate::jira::{ErrorKind, Request};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolAnnotations, ToolEnv};
use std::path::PathBuf;

pub const NAME: &str = "jira_attachment";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    key: String,
    action: String,
    id: Option<String>,
    raw: Option<bool>,
}

pub struct AttachmentTool {
    /// The most a download may write; [`MAX_DOWNLOAD`] outside tests.
    pub(crate) download_limit: u64,
    /// The home the default download folder is under; `$HOME` when `None`.
    pub(crate) home: Option<PathBuf>,
}

impl Default for AttachmentTool {
    fn default() -> Self {
        Self {
            download_limit: MAX_DOWNLOAD,
            home: None,
        }
    }
}

impl Tool<AppContext> for AttachmentTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "List a Jira issue's attachments, download one to this computer, or delete one. \
         Downloads go to the user's download folder (set during install), under the issue \
         key, never replacing a file already there; the reply gives the full path, and \
         files over 100 MB are refused. A delete is confirmed by the user in their MCP \
         client's own dialog; a client that can't show one can't delete attachments \
         through this tool."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "key": {"type": "string", "description": "The issue key, e.g. ENG-123."},
                "action": {
                    "type": "string",
                    "enum": ["list", "download", "delete"],
                    "description": "`list` the attachments, or `download` or `delete` one."
                },
                "id": {
                    "type": "string",
                    "description": "For download and delete: the attachment's ID, as `list` \
                                    or jira_view shows it. It must be one of this issue's."
                }
            }),
            &["key", "action"],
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

impl AttachmentTool {
    pub fn call(&self, args: Value, context: &AppContext, confirm: &dyn Confirm) -> CallToolResult {
        let limits = Limits {
            max: self.download_limit,
            home: self.home.as_deref(),
        };
        run(NAME, args, context, |session, args| {
            attachment(session, args, confirm, limits)
        })
    }
}

fn attachment(session: &Session, args: Args, confirm: &dyn Confirm, limits: Limits) -> Outcome {
    let key = args::issue_key("key", &args.key)?;
    let action = args::required("action", &args.action)?.to_ascii_lowercase();
    let id = args::optional(args.id.as_deref());
    let raw = args.raw.unwrap_or(false);
    match (action.as_str(), id) {
        ("list", None) => list(session, key, raw),
        ("list", Some(_)) => Err("`id` is only for `download` and `delete`"
            .to_string()
            .into()),
        ("download" | "delete", None) => {
            Err(format!("`{action}` needs the attachment's `id`").into())
        }
        ("download", Some(id)) => {
            let id = attachment_id(id)?;
            let (issue, found) = find(session, key, id)?;
            download::download(session, &issue.key, &found, limits)
        }
        ("delete", Some(id)) => delete(session, key, attachment_id(id)?, confirm, raw),
        (other, _) => {
            Err(format!("`action` must be `list`, `download` or `delete`, got {other:?}").into())
        }
    }
}

/// An attachment ID: digits, since it goes into a URL path.
fn attachment_id(id: &str) -> std::result::Result<&str, Failure> {
    if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
        Ok(id)
    } else {
        Err(Failure::Message(format!(
            "`id` must be an attachment ID like 10001, as `list` shows it; got {id:?}"
        )))
    }
}

/// `key`'s attachments: the issue as read, and as sent.
fn read(
    session: &Session,
    key: &str,
    action: &str,
) -> std::result::Result<(Issue, Value), Failure> {
    let value: Value = session.client.json(
        action,
        &Request::get(format!("/rest/api/3/issue/{key}")).query("fields", "attachment"),
    )?;
    Ok((parse(action, &value)?, value))
}

/// The attachment `id` among `key`'s, or an error listing those there are.
/// This is what keeps a stray ID from reaching another issue's file.
fn find(
    session: &Session,
    key: &str,
    id: &str,
) -> std::result::Result<(Issue, Attachment), Failure> {
    let (issue, _) = read(session, key, &format!("reading {key}'s attachments"))?;
    match issue.fields.attachments.iter().find(|a| a.id == id) {
        Some(found) => {
            let found = found.clone();
            Ok((issue, found))
        }
        None => Err(Failure::Message(format!(
            "{} has no attachment with ID {id}, so nothing was done. {}",
            issue.key,
            listing(&issue)
        ))),
    }
}

fn list(session: &Session, key: &str, raw: bool) -> Outcome {
    let (issue, value) = read(session, key, &format!("listing {key}'s attachments"))?;
    if raw {
        return Ok(summary::raw(&value));
    }
    Ok(listing(&issue))
}

/// `ENG-1 has 2 attachments:` and a line each, or that it has none.
fn listing(issue: &Issue) -> String {
    let attachments = &issue.fields.attachments;
    if attachments.is_empty() {
        return format!("{} has no attachments.", issue.key);
    }
    let noun = if attachments.len() == 1 {
        "attachment"
    } else {
        "attachments"
    };
    let mut text = format!("{} has {} {noun}:", issue.key, attachments.len());
    for attachment in attachments {
        text.push_str(&format!("\n- {}", summary::attachment_line(attachment)));
        if let Some(created) = attachment.created.as_deref() {
            text.push_str(&format!(", added {}", summary::when(created)));
        }
        if attachment.author.is_some() {
            text.push_str(&format!(" by {}", person(attachment.author.as_ref(), "?")));
        }
    }
    text
}

fn delete(session: &Session, key: &str, id: &str, confirm: &dyn Confirm, raw: bool) -> Outcome {
    if !confirm.can_confirm() {
        return Ok(format!(
            "This client can't show a confirmation, so sovran_jira won't delete attachments \
             from it. Delete it in Jira: {}",
            summary::browse_url(&session.config.site, key)
        ));
    }
    let (issue, found) = find(session, key, id)?;
    let name = &found.filename;
    let size = found
        .size
        .map_or_else(|| "size unknown".to_string(), summary::size);
    let question = format!(
        "Delete {name} ({size}) from {}? This can't be undone.",
        issue.key
    );
    match confirm::ask(confirm, &question, &format!("Delete {name}")) {
        Answer::Confirmed => {}
        Answer::NotConfirmed(why) => {
            return Ok(format!(
                "Nothing was deleted: {why}. {name} is still on {}.",
                issue.key
            ));
        }
        Answer::Failed(why) => {
            return Err(Failure::Message(format!(
                "Couldn't get the user's confirmation to delete {name} ({why}), so nothing \
                 was deleted."
            )));
        }
    }
    let sent = session.client.send_ignoring_body(
        &format!("deleting {name} from {}", issue.key),
        &Request::delete(format!("/rest/api/3/attachment/{id}")),
    );
    if let Err(err) = sent {
        return Err(match err.kind {
            ErrorKind::Forbidden { .. } => Failure::Message(format!(
                "{}: the account lacks permission to delete this attachment (Jira's Delete \
                 Own Attachments or Delete All Attachments). Nothing was deleted.",
                err.action
            )),
            _ => Failure::Jira(err),
        });
    }
    let action = format!("reading {}'s attachments to confirm the delete", issue.key);
    let (after, value) = read(session, key, &action)?;
    if after.fields.attachments.iter().any(|a| a.id == id) {
        return Err(Failure::Message(format!(
            "Jira accepted deleting {name}, but {} still lists it (ID {id}). Check {} in \
             Jira.",
            issue.key, issue.key
        )));
    }
    if raw {
        return Ok(summary::raw(&value));
    }
    Ok(format!(
        "Deleted {name} ({size}) from {} (confirmed: no longer listed).",
        issue.key
    ))
}
