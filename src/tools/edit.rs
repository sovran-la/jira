//! `jira_edit`: change an issue's summary, description, assignee, labels,
//! priority, due date, components or fix versions. Only the fields given are
//! sent.

use super::args::{self, assignee_property, labels_property, markdown_property, schema};
use super::fields::{self, Extra, NONE};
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
    priority: Option<String>,
    due_date: Option<String>,
    components: Option<Vec<String>>,
    fix_versions: Option<Vec<String>>,
    raw: Option<bool>,
}

pub struct EditTool;

impl Tool<AppContext> for EditTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Edit a Jira issue's summary, description, assignee, labels, priority, due date, \
         components or fix versions. Only the arguments given are changed; at least one is \
         required."
    }

    fn schema(&self) -> Value {
        let mut properties = json!({
            "key": {"type": "string", "description": "The issue key, e.g. ENG-123."},
            "summary": {"type": "string", "description": "The new title."},
            "description": markdown_property(
                "The new body, in markdown; replaces the whole description. An empty \
                 string clears it."
            ),
            "assignee": assignee_property(" `none` unassigns the issue."),
            "labels": labels_property(" to replace the current ones with; [] removes them all")
        });
        for (name, property) in fields::properties(true) {
            properties[name] = property;
        }
        schema(properties, &["key"])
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
    let extra = Extra {
        priority: args::optional(args.priority.as_deref()),
        due_date: args::optional(args.due_date.as_deref()),
        components: args.components.as_deref(),
        fix_versions: args.fix_versions.as_deref(),
    };
    let due = extra.due_date(true)?;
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
    if fields.is_empty() && assignee.is_none() && args.labels.is_none() && extra.is_empty() {
        return Err(
            "nothing to change: give at least one of `summary`, `description`, \
                    `assignee`, `labels`, `priority`, `due_date`, `components` or \
                    `fix_versions`"
                .to_string()
                .into(),
        );
    }
    // How each field sent reads in the reply, where more than its name.
    let mut said: Vec<(String, String)> = Vec::new();
    match assignee {
        Some(none) if none.eq_ignore_ascii_case(NONE) => {
            fields.insert("assignee".into(), Value::Null);
            said.push(("assignee".into(), "assignee (unassigned)".into()));
        }
        Some(assignee) => {
            let assignee = resolve::assignee(&session.client, assignee)?;
            fields.insert("assignee".into(), json!({"accountId": assignee.account_id}));
            said.push((
                "assignee".into(),
                format!("assignee ({})", assignee.describe()),
            ));
        }
        None => {}
    }
    if let Some(labels) = args.labels {
        fields.insert("labels".into(), json!(args::labels(labels)));
    }
    if extra.needs_meta(true) {
        let meta = resolve::editmeta(&session.client, key)?;
        said.extend(extra.apply(&meta, due.as_ref(), true, &mut fields)?);
    }
    let changed: Vec<String> = fields
        .keys()
        .map(|field| {
            said.iter()
                .find(|(key, _)| key == field)
                .map_or_else(|| field.clone(), |(_, text)| text.clone())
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
