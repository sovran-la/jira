//! `jira_edit`: change an issue's summary, description, assignee or labels.
//! Only the fields given are sent.

use super::args::{self, assignee_property, labels_property, schema};
use super::summary;
use super::{Outcome, run};
use crate::adf::markdown_to_adf;
use crate::jira::{Request, resolve};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolEnv};

pub const NAME: &str = "jira_edit";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    key: String,
    summary: Option<String>,
    description: Option<String>,
    assignee: Option<String>,
    labels: Option<Vec<String>>,
    raw: Option<bool>,
}

pub struct EditTool;

impl Tool<AppContext> for EditTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Edit a Jira issue's summary, description, assignee or labels. Only the arguments \
         given are changed; at least one is required."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "key": {"type": "string", "description": "The issue key, e.g. ENG-123."},
                "summary": {"type": "string", "description": "The new title."},
                "description": {
                    "type": "string",
                    "description": "The new body, in markdown; replaces the whole description. \
                                    An empty string clears it."
                },
                "assignee": assignee_property(),
                "labels": labels_property(" to replace the current ones with; [] removes them all")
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

impl EditTool {
    pub fn call(&self, args: Value, context: &AppContext) -> CallToolResult {
        run(NAME, args, context, edit)
    }
}

fn edit(session: &Session, args: Args) -> Outcome {
    let key = args::issue_key("key", &args.key)?;
    let mut fields = Map::new();
    if let Some(summary) = args.summary.as_deref() {
        fields.insert("summary".into(), json!(args::required("summary", summary)?));
    }
    if let Some(description) = args.description.as_deref() {
        fields.insert(
            "description".into(),
            markdown_to_adf(description, &session.config.site, &session.config.projects),
        );
    }
    let assignee = args::optional(args.assignee.as_deref());
    if fields.is_empty() && assignee.is_none() && args.labels.is_none() {
        return Err(
            "nothing to change: give at least one of `summary`, `description`, \
                    `assignee` or `labels`"
                .to_string()
                .into(),
        );
    }
    let assignee = match assignee {
        Some(assignee) => Some(resolve::assignee(&session.client, assignee)?),
        None => None,
    };
    if let Some(assignee) = &assignee {
        fields.insert("assignee".into(), json!({"accountId": assignee.account_id}));
    }
    if let Some(labels) = args.labels {
        fields.insert("labels".into(), json!(args::labels(labels)));
    }
    // The assignee named, so the agent sees who it resolved to.
    let changed: Vec<String> = fields
        .keys()
        .map(|field| match &assignee {
            Some(assignee) if field == "assignee" => {
                format!("assignee ({})", assignee.describe())
            }
            _ => field.clone(),
        })
        .collect();
    let changed = changed.join(", ");
    session.client.send_ignoring_body(
        &format!("updating {key}"),
        &Request::put(
            format!("/rest/api/3/issue/{key}"),
            json!({"fields": fields}),
        ),
    )?;
    if args.raw.unwrap_or(false) {
        return Ok(summary::raw_no_content("the edit"));
    }
    Ok(format!(
        "Updated {key}: {changed}.\n{}",
        summary::browse_url(&session.config.site, key)
    ))
}
