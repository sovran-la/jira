//! `jira_search`: JQL in, one line per issue out.

use super::args::{self, schema};
use super::summary::{self, LINE_FIELDS};
use super::{Outcome, run};
use crate::jira::Request;
use crate::jira::issues::{Issue, SearchPage, parse};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolEnv};

pub const NAME: &str = "jira_search";

/// Issues returned when `limit` isn't given.
pub const DEFAULT_LIMIT: u64 = 20;

/// The most `limit` may ask for; larger is refused, not clamped, so the
/// agent knows it didn't get what it asked for.
pub const MAX_LIMIT: u64 = 100;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    jql: String,
    limit: Option<u64>,
    fields: Option<Vec<String>>,
    raw: Option<bool>,
}

pub struct SearchTool;

impl Tool<AppContext> for SearchTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Search Jira issues with JQL. Returns one line per issue: key | type | status | \
         assignee | summary, and says when more issues match than were returned."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "jql": {
                    "type": "string",
                    "description": "The JQL query, e.g. `project = ENG AND status = \"In Progress\" \
                                    ORDER BY updated DESC` or `assignee = currentUser() AND \
                                    resolution = Unresolved`."
                },
                "limit": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": MAX_LIMIT,
                    "default": DEFAULT_LIMIT,
                    "description": "How many issues to return, 1 to 100. Defaults to 20."
                },
                "fields": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "Extra Jira field IDs to show under each issue (e.g. \
                                    `priority`, `labels`, `duedate`, `customfield_10016`). \
                                    Key, type, status, assignee and summary are always shown."
                }
            }),
            &["jql"],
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

impl SearchTool {
    pub fn call(&self, args: Value, context: &AppContext) -> CallToolResult {
        run(NAME, args, context, search)
    }
}

fn search(session: &Session, args: Args) -> Outcome {
    let jql = args::required("jql", &args.jql)?;
    let limit = args.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(format!("`limit` must be from 1 to {MAX_LIMIT}, got {limit}").into());
    }
    let extra = extra_fields(args.fields.as_deref().unwrap_or_default());
    let fields: Vec<&str> = LINE_FIELDS
        .iter()
        .copied()
        .chain(extra.iter().map(String::as_str))
        .collect();
    let request = Request::get("/rest/api/3/search/jql")
        .query("jql", jql)
        .query("maxResults", limit.to_string())
        .query("fields", fields.join(","));
    let action = "searching issues";
    let value: Value = session.client.json(action, &request)?;
    if args.raw.unwrap_or(false) {
        return Ok(summary::raw(&value));
    }
    let page: SearchPage = parse(action, &value)?;
    if page.issues.is_empty() {
        return Ok("No issues match that JQL.".into());
    }
    let mut lines = Vec::with_capacity(page.issues.len() + 1);
    for value in &page.issues {
        let issue: Issue = parse(action, value)?;
        lines.push(summary::issue_line(&issue));
        if !extra.is_empty() {
            let shown: Vec<String> = extra
                .iter()
                .map(|field| {
                    let value = value.pointer(&format!("/fields/{field}"));
                    format!(
                        "{field}: {}",
                        summary::field_value(value.unwrap_or(&Value::Null))
                    )
                })
                .collect();
            lines.push(format!("  {}", shown.join("; ")));
        }
    }
    if page.has_more() {
        lines.push(format!(
            "More issues match than the {} shown; narrow the JQL or raise `limit` (max {MAX_LIMIT}).",
            page.issues.len()
        ));
    }
    Ok(lines.join("\n"))
}

/// The extra fields asked for: comma-separated entries split, blanks and
/// the always-shown fields dropped, repeats kept once, order kept.
fn extra_fields(given: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for field in given.iter().flat_map(|f| f.split(',')).map(str::trim) {
        if !field.is_empty() && !LINE_FIELDS.contains(&field) && !out.iter().any(|f| f == field) {
            out.push(field.to_string());
        }
    }
    out
}
