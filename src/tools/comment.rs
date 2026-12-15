//! `jira_comment`: add a markdown comment to an issue.

use super::args::{self, markdown_property, schema};
use super::summary;
use super::{Outcome, run};
use crate::adf::markdown_to_adf;
use crate::jira::Request;
use crate::jira::issues::{Created, parse};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolEnv};

pub const NAME: &str = "jira_comment";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    key: String,
    body: String,
    raw: Option<bool>,
}

pub struct CommentTool;

impl Tool<AppContext> for CommentTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Add a comment to a Jira issue. The body is markdown; issue keys of the configured \
         projects, and full browse URLs on the Jira site, become smart links."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "key": {"type": "string", "description": "The issue key, e.g. ENG-123."},
                "body": markdown_property("The comment, in markdown.")
            }),
            &["key", "body"],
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

impl CommentTool {
    pub fn call(&self, args: Value, context: &AppContext) -> CallToolResult {
        run(NAME, args, context, comment)
    }
}

fn comment(session: &Session, args: Args) -> Outcome {
    let key = args::issue_key("key", &args.key)?;
    let body = args::required("body", &args.body)?;
    let action = format!("commenting on {key}");
    let response: Value = session.client.json(
        &action,
        &Request::post(
            format!("/rest/api/3/issue/{key}/comment"),
            json!({"body": markdown_to_adf(body, &session.config.site, &session.config.projects)}),
        ),
    )?;
    if args.raw.unwrap_or(false) {
        return Ok(summary::raw(&response));
    }
    let created: Created = parse(&action, &response)?;
    Ok(format!(
        "Commented on {key} (comment {}).\n{}",
        created.id,
        summary::browse_url(&session.config.site, key)
    ))
}
