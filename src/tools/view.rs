//! `jira_view`: one issue's header, description and latest comments.

use super::args::{self, schema};
use super::summary::{self, named, person};
use super::{Outcome, run};
use crate::adf::adf_to_markdown;
use crate::jira::Request;
use crate::jira::issues::{CommentPage, Issue, parse};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolEnv};
use std::fmt::Write;

pub const NAME: &str = "jira_view";

/// Comments shown when `comments` isn't given.
pub const DEFAULT_COMMENTS: u64 = 5;

/// The most comments one view shows (Jira's own page cap is 100).
pub const MAX_COMMENTS: u64 = 100;

/// Exactly the fields the view renders.
pub const VIEW_FIELDS: &str = "summary,issuetype,status,priority,assignee,reporter,parent,labels,\
issuelinks,description,duedate,components,fixVersions,watches,attachment";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    key: String,
    comments: Option<u64>,
    raw: Option<bool>,
}

pub struct ViewTool;

impl Tool<AppContext> for ViewTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Show one Jira issue: key, summary, type, status, priority, assignee, reporter, \
         parent, labels, and when set its due date, components, fix versions, watcher count, \
         links and attachments (name, size, ID), then the description as markdown, then \
         the latest comments (oldest first) with author and date."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "key": {"type": "string", "description": "The issue key, e.g. ENG-123."},
                "comments": {
                    "type": "integer",
                    "minimum": 0,
                    "maximum": MAX_COMMENTS,
                    "default": DEFAULT_COMMENTS,
                    "description": "How many of the most recent comments to show, 0 to 100. \
                                    Defaults to 5; 0 skips comments."
                }
            }),
            &["key"],
        )
    }

    fn execute(
        &self,
        args: Value,
        context: &mut AppContext,
        _env: &ToolEnv,
    ) -> Result<CallToolResult> {
        Ok(self.call(args, context))
    }
}

impl ViewTool {
    pub fn call(&self, args: Value, context: &AppContext) -> CallToolResult {
        run(NAME, args, context, view)
    }
}

fn view(session: &Session, args: Args) -> Outcome {
    let key = args::issue_key("key", &args.key)?;
    let count = args.comments.unwrap_or(DEFAULT_COMMENTS);
    if count > MAX_COMMENTS {
        return Err(format!("`comments` must be from 0 to {MAX_COMMENTS}, got {count}").into());
    }
    let action = format!("reading {key}");
    let issue_value: Value = session.client.json(
        &action,
        &Request::get(format!("/rest/api/3/issue/{key}")).query("fields", VIEW_FIELDS),
    )?;
    // The newest `count`, server-side: newest first, one page of `count`.
    let comments_action = format!("reading {key}'s comments");
    let comments_value: Option<Value> = if count == 0 {
        None
    } else {
        Some(
            session.client.json(
                &comments_action,
                &Request::get(format!("/rest/api/3/issue/{key}/comment"))
                    .query("orderBy", "-created")
                    .query("startAt", "0")
                    .query("maxResults", count.to_string()),
            )?,
        )
    };
    if args.raw.unwrap_or(false) {
        return Ok(summary::raw(&json!({
            "issue": issue_value,
            "comments": comments_value,
        })));
    }
    let issue: Issue = parse(&action, &issue_value)?;
    let mut text = header(&session.config.site, &issue);
    let description = issue
        .fields
        .description
        .as_ref()
        .map(adf_to_markdown)
        .unwrap_or_default();
    let _ = write!(text, "\nDescription:\n");
    text.push_str(if description.is_empty() {
        "(none)"
    } else {
        &description
    });
    text.push('\n');
    if let Some(value) = comments_value {
        let page: CommentPage = parse(&comments_action, &value)?;
        text.push_str(&comments(&page));
    }
    Ok(text.trim_end().to_string())
}

fn header(site: &str, issue: &Issue) -> String {
    let fields = &issue.fields;
    let mut text = format!(
        "{}: {}\n",
        issue.key,
        fields.summary.as_deref().unwrap_or("")
    );
    let _ = writeln!(
        text,
        "Type: {} | Status: {} | Priority: {}",
        named(fields.issuetype.as_ref()),
        named(fields.status.as_ref()),
        named(fields.priority.as_ref()),
    );
    let _ = writeln!(
        text,
        "Assignee: {} | Reporter: {}",
        person(fields.assignee.as_ref(), "Unassigned"),
        person(fields.reporter.as_ref(), "-"),
    );
    let parent =
        fields
            .parent
            .as_ref()
            .map_or("none".to_string(), |parent| match parent.summary() {
                Some(summary) => format!("{} {summary}", parent.key),
                None => parent.key.clone(),
            });
    let _ = writeln!(text, "Parent: {parent}");
    let labels = if fields.labels.is_empty() {
        "none".to_string()
    } else {
        fields.labels.join(", ")
    };
    let _ = writeln!(text, "Labels: {labels}");
    if let Some(due) = fields.duedate.as_deref().filter(|due| !due.is_empty()) {
        let _ = writeln!(text, "Due: {due}");
    }
    for (heading, values) in [
        ("Components", &fields.components),
        ("Fix versions", &fields.fix_versions),
    ] {
        if !values.is_empty() {
            let names: Vec<&str> = values.iter().map(|value| value.name.as_str()).collect();
            let _ = writeln!(text, "{heading}: {}", names.join(", "));
        }
    }
    if let Some(watches) = fields.watches.as_ref().filter(|w| w.watch_count > 0) {
        let _ = writeln!(text, "Watchers: {}", watches.watch_count);
    }
    let links: Vec<String> = fields
        .issuelinks
        .iter()
        .filter_map(summary::link_line)
        .collect();
    if links.is_empty() {
        text.push_str("Links: none\n");
    } else {
        text.push_str("Links:\n");
        for link in links {
            let _ = writeln!(text, "- {link}");
        }
    }
    if !fields.attachments.is_empty() {
        text.push_str("Attachments:\n");
        for attachment in &fields.attachments {
            let _ = writeln!(text, "- {}", summary::attachment_line(attachment));
        }
    }
    let _ = writeln!(text, "URL: {}", summary::browse_url(site, &issue.key));
    text
}

/// Jira sent the newest first; show them oldest first.
fn comments(page: &CommentPage) -> String {
    let shown = page.comments.len() as u64;
    let total = page.total.unwrap_or(shown).max(shown);
    if total == 0 {
        return "\nComments: none\n".into();
    }
    let mut text = if total > shown {
        format!("\nComments (latest {shown} of {total}, oldest first):\n")
    } else {
        format!("\nComments ({total}, oldest first):\n")
    };
    for comment in page.comments.iter().rev() {
        let author = person(comment.author.as_ref(), "Unknown");
        let byline = match comment.created.as_deref() {
            Some(created) => format!("{author}, {}", summary::when(created)),
            None => author.to_string(),
        };
        let body = comment
            .body
            .as_ref()
            .map(adf_to_markdown)
            .unwrap_or_default();
        let _ = write!(text, "\n{byline}:\n{body}\n");
    }
    text
}
