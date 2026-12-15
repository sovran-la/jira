//! `jira_create`: a new issue, or with `parent` a child of that issue (a
//! sub-task by default, or the given type, such as a Story under an Epic),
//! confirmed by reading the parent back.

use super::args::{self, assignee_property, labels_property, markdown_property, schema};
use super::fields::{self, Extra};
use super::summary;
use super::{Failure, Outcome, run};
use crate::adf::markdown_to_adf;
use crate::jira::issues::{Created, Issue, IssueTypes, parse};
use crate::jira::{Request, resolve};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolEnv};

pub const NAME: &str = "jira_create";

/// Issue types asked for in one page; no project has more.
pub const ISSUE_TYPE_PAGE: u32 = 200;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    summary: String,
    description: Option<String>,
    #[serde(rename = "type")]
    issue_type: Option<String>,
    project: Option<String>,
    parent: Option<String>,
    assignee: Option<String>,
    labels: Option<Vec<String>>,
    priority: Option<String>,
    due_date: Option<String>,
    components: Option<Vec<String>>,
    fix_versions: Option<Vec<String>>,
    raw: Option<bool>,
}

pub struct CreateTool;

impl Tool<AppContext> for CreateTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Create a Jira issue. With `parent` and no `type`, creates a sub-task under that \
         issue. With `parent` and a type such as Story or Task, creates that type with \
         `parent` set (e.g. a Story under an Epic); Jira decides whether it allows the \
         pairing, and its error is returned if not. A sub-task type always needs `parent`. \
         Confirms the parent took before reporting success. Can also set assignee, labels, \
         priority, due date, components and fix versions. Returns the new key and its URL."
    }

    fn schema(&self) -> Value {
        let mut properties = json!({
                "summary": {"type": "string", "description": "The issue's title."},
                "description": markdown_property("The body, in markdown."),
                "type": {
                    "type": "string",
                    "description": "Issue type name as the project has it (Task, Bug, Story, \
                                    ...), any case. Defaults to Task, or to the project's \
                                    sub-task type when `parent` is given. With \
                                    `parent`, a non-sub-task type (e.g. Story under \
                                    an Epic) is sent as given."
                },
                "project": {
                    "type": "string",
                    "description": "Project key. Defaults to the user's default project."
                },
                "parent": {
                    "type": "string",
                    "description": "Issue key of the new issue's parent, e.g. ENG-123. \
                                    Without `type`, the new issue is a sub-task of it; \
                                    with `type`, it is that type with this parent \
                                    (e.g. a Story under an Epic), if Jira allows it."
                },
                "assignee": assignee_property(""),
                "labels": labels_property(" to set")
        });
        for (name, property) in fields::properties(false) {
            properties[name] = property;
        }
        schema(properties, &["summary"])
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

impl CreateTool {
    pub fn call(&self, args: Value, context: &AppContext) -> CallToolResult {
        run(NAME, args, context, create)
    }
}

fn create(session: &Session, args: Args) -> Outcome {
    let config = &session.config;
    let client = &session.client;
    let summary_text = args::required("summary", &args.summary)?;
    let project = match args::optional(args.project.as_deref()) {
        Some(project) => args::project_key(project)?,
        None => config.default_project.as_str(),
    };
    let parent = match args::optional(args.parent.as_deref()) {
        Some(parent) => Some(args::issue_key("parent", parent)?),
        None => None,
    };
    let extra = Extra {
        priority: args::optional(args.priority.as_deref()),
        due_date: args::optional(args.due_date.as_deref()),
        components: args.components.as_deref(),
        fix_versions: args.fix_versions.as_deref(),
    };
    let due = extra.due_date(false)?;

    let types: IssueTypes = client.json(
        &format!("listing {project}'s issue types"),
        &Request::get(format!("/rest/api/3/issue/createmeta/{project}/issuetypes"))
            .query("maxResults", ISSUE_TYPE_PAGE.to_string()),
    )?;
    let requested = args::optional(args.issue_type.as_deref());
    let issue_type = resolve::issue_type(&types.issue_types, requested, parent.is_some(), project)?;

    let mut fields = Map::new();
    fields.insert("project".into(), json!({"key": project}));
    fields.insert("summary".into(), json!(summary_text));
    fields.insert("issuetype".into(), json!({"id": issue_type.id}));
    if let Some(description) = args.description.as_deref() {
        fields.insert(
            "description".into(),
            markdown_to_adf(description, &config.site, &config.projects),
        );
    }
    if let Some(parent) = parent {
        fields.insert("parent".into(), args::issue_ref(parent));
    }
    let assignee = match args::optional(args.assignee.as_deref()) {
        Some(assignee) => Some(resolve::assignee(client, assignee)?),
        None => None,
    };
    if let Some(assignee) = &assignee {
        fields.insert("assignee".into(), json!({"accountId": assignee.account_id}));
    }
    if let Some(labels) = args.labels {
        fields.insert("labels".into(), json!(args::labels(labels)));
    }
    let mut said = Vec::new();
    if extra.needs_meta(false) {
        let meta = resolve::createmeta(client, project, &issue_type.id, &issue_type.name)?;
        said = extra.apply(&meta, due.as_ref(), false, &mut fields)?;
    }

    let action = format!("creating the issue in {project}");
    let response: Value = client.json(
        &action,
        &Request::post("/rest/api/3/issue", json!({"fields": fields})),
    )?;
    let created: Created = parse(&action, &response)?;
    let key = created
        .key
        .ok_or_else(|| Failure::Message(format!("{action}: Jira's reply had no issue key")))?;

    let mut text = format!("Created {key} ({})", issue_type.name);
    if let Some(parent) = parent {
        let parent_key = confirm_parent(session, &key, parent)?;
        text.push_str(&format!(" under {parent_key}"));
    }
    if let Some(assignee) = &assignee {
        text.push_str(&format!(", assigned to {}", assignee.describe()));
    }
    if !said.is_empty() {
        let said: Vec<String> = said.into_iter().map(|(_, text)| text).collect();
        text.push_str(&format!(", with {}", said.join(", ")));
    }
    if args.raw.unwrap_or(false) {
        return Ok(summary::raw(&response));
    }
    Ok(format!(
        "{text}: {summary_text}\n{}",
        summary::browse_url(&config.site, &key)
    ))
}

/// Read `key` back and check Jira recorded `parent` (a key or a numeric ID)
/// as its parent, returning the parent's key. The issue exists either way,
/// so a mismatch says so rather than hiding it.
fn confirm_parent(
    session: &Session,
    key: &str,
    parent: &str,
) -> std::result::Result<String, Failure> {
    let action = format!("reading back {key} to confirm its parent");
    let value: Value = session.client.json(
        &action,
        &Request::get(format!("/rest/api/3/issue/{key}")).query("fields", "parent"),
    )?;
    let issue: Issue = parse(&action, &value)?;
    match issue.fields.parent {
        Some(found) if found.is(parent) => Ok(found.key),
        Some(found) => Err(Failure::Message(format!(
            "Created {key}, but Jira shows its parent as {} instead of {parent}. Check \
             {key} before relying on it.",
            found.key
        ))),
        None => Err(Failure::Message(format!(
            "Created {key}, but Jira shows no parent on it, not {parent}. Check {key} \
             before relying on it."
        ))),
    }
}
