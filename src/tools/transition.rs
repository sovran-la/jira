//! `jira_transition`: list the transitions available from an issue's current
//! status, or make one by transition or target status name.

use super::args::{self, schema};
use super::summary;
use super::{Outcome, run};
use crate::jira::Request;
use crate::jira::issues::{Transition, Transitions, parse};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolEnv};

pub const NAME: &str = "jira_transition";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    key: String,
    to: Option<String>,
    raw: Option<bool>,
}

pub struct TransitionTool;

impl Tool<AppContext> for TransitionTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Move a Jira issue through its workflow. Without `to`, lists the transitions available \
         from its current status (transition -> resulting status). With `to`, makes the \
         transition whose name or resulting status matches, any case; when none or several \
         match, lists what is available instead of guessing."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "key": {"type": "string", "description": "The issue key, e.g. ENG-123."},
                "to": {
                    "type": "string",
                    "description": "A transition name (e.g. `Start Progress`) or the status to \
                                    end up in (e.g. `Done`). Leave out to list the options."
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

impl TransitionTool {
    pub fn call(&self, args: Value, context: &AppContext) -> CallToolResult {
        run(NAME, args, context, transition)
    }
}

fn transition(session: &Session, args: Args) -> Outcome {
    let key = args::issue_key("key", &args.key)?;
    let raw = args.raw.unwrap_or(false);
    let action = format!("listing {key}'s transitions");
    let value: Value = session.client.json(
        &action,
        &Request::get(format!("/rest/api/3/issue/{key}/transitions")),
    )?;
    let Some(wanted) = args::optional(args.to.as_deref()) else {
        if raw {
            return Ok(summary::raw(&value));
        }
        let list: Transitions = parse(&action, &value)?;
        return Ok(listing(key, &list.transitions, None));
    };
    let list: Transitions = parse(&action, &value)?;
    let chosen = choose(&list.transitions, wanted)
        .map_err(|lead| listing(key, &list.transitions, Some(&lead)))?;
    session.client.send_ignoring_body(
        &format!("moving {key} to {}", chosen.target()),
        &Request::post(
            format!("/rest/api/3/issue/{key}/transitions"),
            json!({"transition": {"id": chosen.id}}),
        ),
    )?;
    if raw {
        return Ok(summary::raw_no_content("the transition"));
    }
    Ok(format!(
        "{key} moved to {} (transition {:?}).",
        chosen.target(),
        chosen.name
    ))
}

/// The one transition `wanted` names: by transition name first, then by
/// target status, ignoring case and surrounding space. None or several at
/// the deciding step is an error saying which, for the listing to follow.
fn choose<'a>(
    transitions: &'a [Transition],
    wanted: &str,
) -> std::result::Result<&'a Transition, String> {
    let by_name: Vec<&Transition> = transitions
        .iter()
        .filter(|t| t.name.trim().eq_ignore_ascii_case(wanted))
        .collect();
    let candidates = if by_name.is_empty() {
        transitions
            .iter()
            .filter(|t| t.target().trim().eq_ignore_ascii_case(wanted))
            .collect()
    } else {
        by_name
    };
    match candidates.as_slice() {
        [only] => Ok(only),
        [] => Err(format!("No transition or status matches {wanted:?}.")),
        _ => Err(format!(
            "{wanted:?} matches more than one transition; pass the transition name instead."
        )),
    }
}

/// `Transitions available for ENG-1:` and one `- name -> status` per line,
/// after `lead` when there is one.
fn listing(key: &str, transitions: &[Transition], lead: Option<&str>) -> String {
    let mut text = lead.map(|lead| format!("{lead} ")).unwrap_or_default();
    if transitions.is_empty() {
        text.push_str(&format!(
            "No transitions are available for {key} from its current status."
        ));
        return text;
    }
    text.push_str(&format!("Transitions available for {key}:"));
    for t in transitions {
        text.push_str(&format!("\n- {} -> {}", t.name, t.target()));
    }
    text
}
