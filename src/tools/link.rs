//! `jira_link`: "`from` <relation> `to`", with the direction confirmed by
//! reading `from`'s links back.

use super::args::{self, schema};
use super::summary;
use super::{Failure, Outcome, run};
use crate::jira::Request;
use crate::jira::issues::{Issue, LinkType, LinkTypes, parse};
use crate::jira::resolve::{self, Relation};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolEnv};

pub const NAME: &str = "jira_link";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    from: String,
    relation: String,
    to: String,
    raw: Option<bool>,
}

pub struct LinkTool;

impl Tool<AppContext> for LinkTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Link two Jira issues so that it reads \"<from> <relation> <to>\", e.g. from ENG-1, \
         relation \"is blocked by\", to ENG-2. Reads the link back and confirms its direction."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "from": {"type": "string", "description": "The issue the sentence starts with, e.g. ENG-1."},
                "relation": {
                    "type": "string",
                    "description": "The link phrase as Jira shows it, any case: e.g. `blocks`, \
                                    `is blocked by`, `relates to`, `duplicates`, `is duplicated \
                                    by`, `clones`. An unknown phrase is an error listing them all."
                },
                "to": {"type": "string", "description": "The issue the sentence ends with, e.g. ENG-2."}
            }),
            &["from", "relation", "to"],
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

impl LinkTool {
    pub fn call(&self, args: Value, context: &AppContext) -> CallToolResult {
        run(NAME, args, context, link)
    }
}

fn link(session: &Session, args: Args) -> Outcome {
    let from = args::issue_key("from", &args.from)?;
    let to = args::issue_key("to", &args.to)?;
    let phrase = args::required("relation", &args.relation)?;
    if from.eq_ignore_ascii_case(to) {
        return Err(
            "`from` and `to` are the same issue; Jira can't link an issue to itself"
                .to_string()
                .into(),
        );
    }
    let client = &session.client;
    let types: LinkTypes = client.json(
        "listing the link types",
        &Request::get("/rest/api/3/issueLinkType"),
    )?;
    let relation = resolve::relation(&types.issue_link_types, phrase)?;
    let ends = resolve::link_ends(relation.direction, from, to);
    let type_ref = match &relation.link_type.id {
        Some(id) => json!({"id": id}),
        None => json!({"name": relation.link_type.name}),
    };
    let sentence = format!("{from} {} {to}", relation.phrase());
    client.send_ignoring_body(
        &format!("linking {sentence}"),
        &Request::post(
            "/rest/api/3/issueLink",
            json!({
                "type": type_ref,
                "inwardIssue": {"key": ends.inward_issue},
                "outwardIssue": {"key": ends.outward_issue},
            }),
        ),
    )?;

    let action = format!("reading {from}'s links to confirm the new one");
    let value: Value = client.json(
        &action,
        &Request::get(format!("/rest/api/3/issue/{from}")).query("fields", "issuelinks"),
    )?;
    let issue: Issue = parse(&action, &value)?;
    confirm(&issue, &relation, from, to, &sentence)?;
    if args.raw.unwrap_or(false) {
        return Ok(summary::raw(&value));
    }
    Ok(format!("Linked: {sentence} (confirmed on {from})."))
}

/// Whether `issue` (`from`) now shows a link of the relation's type to `to`
/// reading the way it was asked. A symmetric phrase (`relates to`) reads
/// right either way.
fn confirm(
    issue: &Issue,
    relation: &Relation,
    from: &str,
    to: &str,
    sentence: &str,
) -> std::result::Result<(), Failure> {
    let readings: Vec<resolve::Direction> = issue
        .fields
        .issuelinks
        .iter()
        .filter(|entry| same_type(&entry.link_type, &relation.link_type))
        .filter_map(resolve::reading)
        .filter(|(_, other)| other.key.eq_ignore_ascii_case(to))
        .map(|(direction, _)| direction)
        .collect();
    if readings
        .iter()
        .any(|d| *d == relation.direction || relation.is_symmetric())
    {
        return Ok(());
    }
    if let Some(found) = readings.first() {
        return Err(Failure::Message(format!(
            "Jira recorded the link backwards: {from} shows \"{}\", not \"{sentence}\". \
             Remove it in Jira and report this; the link direction mapping needs fixing.",
            summary::link_sentence(from, &relation.link_type, *found, to)
        )));
    }
    Err(Failure::Message(format!(
        "Jira accepted the link, but {from} shows no {:?} link to {to} afterwards, so \
         \"{sentence}\" isn't confirmed. Check {from} in Jira.",
        relation.link_type.name
    )))
}

/// The same link type: by ID when both have one, else by name.
fn same_type(a: &LinkType, b: &LinkType) -> bool {
    match (&a.id, &b.id) {
        (Some(a), Some(b)) => a == b,
        _ => a.name.eq_ignore_ascii_case(&b.name),
    }
}
