//! `jira_link`: "`from` <relation> `to`", with the direction checked by
//! reading `from`'s links before and after, and judging only the link the
//! call added.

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
use std::collections::HashSet;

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
    let sentence = format!("{from} {} {to}", relation.phrase());

    let (before, _) = read_links(
        session,
        from,
        &format!("reading {from}'s links before linking"),
    )?;
    // One may be the key and the other the numeric ID of the same issue.
    if before.is(to) {
        return Err(format!(
            "`from` ({from}) and `to` ({to}) are the same issue, {}; Jira can't link an \
             issue to itself",
            before.key
        )
        .into());
    }
    let ends = resolve::link_ends(relation.direction, from, to);
    let type_ref = match &relation.link_type.id {
        Some(id) => json!({"id": id}),
        None => json!({"name": relation.link_type.name}),
    };
    client.send_ignoring_body(
        &format!("linking {sentence}"),
        &Request::post(
            "/rest/api/3/issueLink",
            json!({
                "type": type_ref,
                "inwardIssue": args::issue_ref(ends.inward_issue),
                "outwardIssue": args::issue_ref(ends.outward_issue),
            }),
        ),
    )?;

    let action = format!("reading {from}'s links to confirm the new one");
    let (after, value) = read_links(session, from, &action)?;
    let existed: HashSet<&str> = before
        .fields
        .issuelinks
        .iter()
        .filter_map(|entry| entry.id.as_deref())
        .collect();
    let text = confirm(&after, &existed, &relation, from, to, &sentence)?;
    if args.raw.unwrap_or(false) {
        return Ok(summary::raw(&value));
    }
    Ok(text)
}

/// `GET /rest/api/3/issue/{key}?fields=issuelinks`, as an [`Issue`] and as
/// sent.
fn read_links(
    session: &Session,
    key: &str,
    action: &str,
) -> std::result::Result<(Issue, Value), Failure> {
    let value: Value = session.client.json(
        action,
        &Request::get(format!("/rest/api/3/issue/{key}")).query("fields", "issuelinks"),
    )?;
    Ok((parse(action, &value)?, value))
}

/// Judge the link this call added: an entry on `after` (`from`) of the
/// relation's type to `to` whose ID wasn't among `existed` (its IDs before
/// the POST). One reading as asked, or a symmetric phrase, confirms it; one
/// reading the other way is reported as backwards, whatever was already
/// there. With no new entry, a link already reading as asked before the POST
/// means Jira kept the existing one and added nothing, and says so. That is
/// what Jira Cloud does with a repeated link in either phrasing (a 201, the
/// same single entry and ID; pinned by `tests/live/links.rs`). Otherwise
/// nothing shows. Entries without an ID can't be told old from new
/// and are ignored.
///
/// What this proves: the POST mapping ([`resolve::link_ends`]) agrees with
/// how a link entry reads ([`resolve::reading`]). It doesn't prove that model
/// of Jira's GET shape; the live suite pins that.
fn confirm(
    after: &Issue,
    existed: &HashSet<&str>,
    relation: &Relation,
    from: &str,
    to: &str,
    sentence: &str,
) -> std::result::Result<String, Failure> {
    let reads_as_asked =
        |d: &resolve::Direction| *d == relation.direction || relation.is_symmetric();
    let matching: Vec<(bool, resolve::Direction)> = after
        .fields
        .issuelinks
        .iter()
        .filter(|entry| same_type(&entry.link_type, &relation.link_type))
        .filter_map(|entry| {
            let id = entry.id.as_deref()?;
            let (direction, other) = resolve::reading(entry)?;
            other.is(to).then(|| (!existed.contains(id), direction))
        })
        .collect();
    let new: Vec<resolve::Direction> = matching.iter().filter(|m| m.0).map(|m| m.1).collect();
    if new.iter().any(reads_as_asked) {
        return Ok(format!("Linked: {sentence} (confirmed on {from})."));
    }
    if let Some(found) = new.first() {
        return Err(Failure::Message(format!(
            "Jira recorded the link backwards: {from} shows \"{}\", not \"{sentence}\". \
             Remove it in Jira and report this; the link direction mapping needs fixing.",
            summary::link_sentence(from, &relation.link_type, *found, to)
        )));
    }
    if matching.iter().any(|m| reads_as_asked(&m.1)) {
        return Ok(format!(
            "Already linked: {sentence}. {from} showed this link before the call, and \
             Jira added no second one."
        ));
    }
    Err(Failure::Message(format!(
        "Jira accepted the link, but {from} shows no new {:?} link to {to} afterwards, so \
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
