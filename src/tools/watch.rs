//! `jira_watch`: list an issue's watchers, or add or remove one, with the
//! change confirmed by reading the list back.

use super::args::{self, schema};
use super::summary;
use super::{Failure, Outcome, run};
use crate::jira::Request;
use crate::jira::attachments::Watchers;
use crate::jira::issues::parse;
use crate::jira::resolve::{self, Assignee};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolEnv};

pub const NAME: &str = "jira_watch";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    key: String,
    action: String,
    user: Option<String>,
    raw: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    List,
    Add,
    Remove,
}

pub struct WatchTool;

impl Tool<AppContext> for WatchTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "List a Jira issue's watchers, or add or remove one. Adding someone already \
         watching, or removing someone who isn't, says so and changes nothing. A change is \
         confirmed by reading the watchers back."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "key": {"type": "string", "description": "The issue key, e.g. ENG-123."},
                "action": {
                    "type": "string",
                    "enum": ["list", "add", "remove"],
                    "description": "`list` the watchers, or `add` or `remove` one."
                },
                "user": {
                    "type": "string",
                    "description": "For add and remove: `me` (the default), an email, a full \
                                    display name, or an Atlassian account ID, matched the way \
                                    assignee is."
                }
            }),
            &["key", "action"],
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

impl WatchTool {
    pub fn call(&self, args: Value, context: &AppContext) -> CallToolResult {
        run(NAME, args, context, watch)
    }
}

fn watch(session: &Session, args: Args) -> Outcome {
    let key = args::issue_key("key", &args.key)?;
    let action = match args::required("action", &args.action)?
        .to_ascii_lowercase()
        .as_str()
    {
        "list" => Action::List,
        "add" => Action::Add,
        "remove" => Action::Remove,
        other => {
            return Err(
                format!("`action` must be `list`, `add` or `remove`, got {other:?}").into(),
            );
        }
    };
    let user = args::optional(args.user.as_deref());
    let raw = args.raw.unwrap_or(false);
    if action == Action::List {
        if user.is_some() {
            return Err(
                "`user` is only for `add` and `remove`; `list` shows everyone"
                    .to_string()
                    .into(),
            );
        }
        let (watchers, value) = read(session, key, &format!("listing {key}'s watchers"))?;
        return Ok(if raw {
            summary::raw(&value)
        } else {
            list(key, &watchers)
        });
    }

    let user = resolve::assignee(&session.client, user.unwrap_or("me"))?;
    let who = user.describe();
    let (before, value) = read(session, key, &format!("reading {key}'s watchers"))?;
    let adding = action == Action::Add;
    if before.includes(&user.account_id) == adding {
        if raw {
            return Ok(summary::raw(&value));
        }
        return Ok(if adding {
            format!("{who} is already watching {key}; nothing changed.")
        } else {
            format!("{who} isn't watching {key}; nothing changed.")
        });
    }
    let path = format!("/rest/api/3/issue/{key}/watchers");
    if adding {
        session.client.send_ignoring_body(
            &format!("adding {who} as a watcher of {key}"),
            &Request::post(path, json!(user.account_id)),
        )?;
    } else {
        session.client.send_ignoring_body(
            &format!("removing {who} from {key}'s watchers"),
            &Request::delete(path).query("accountId", &user.account_id),
        )?;
    }
    let action = format!("reading {key}'s watchers to confirm the change");
    let (after, value) = read(session, key, &action)?;
    confirm(key, &user, adding, &after)?;
    if raw {
        return Ok(summary::raw(&value));
    }
    Ok(if adding {
        format!("{who} is now watching {key} (confirmed).")
    } else {
        format!("{who} is no longer watching {key} (confirmed).")
    })
}

/// `GET /rest/api/3/issue/{key}/watchers`, read and as sent.
fn read(
    session: &Session,
    key: &str,
    action: &str,
) -> std::result::Result<(Watchers, Value), Failure> {
    let value: Value = session.client.json(
        action,
        &Request::get(format!("/rest/api/3/issue/{key}/watchers")),
    )?;
    Ok((parse(action, &value)?, value))
}

/// The read-back agrees with the change, or the error saying it doesn't.
fn confirm(
    key: &str,
    user: &Assignee,
    adding: bool,
    after: &Watchers,
) -> std::result::Result<(), Failure> {
    let who = user.describe();
    match (adding, after.includes(&user.account_id)) {
        (true, true) | (false, false) => Ok(()),
        (true, false) => Err(Failure::Message(format!(
            "Jira accepted adding {who} as a watcher of {key}, but {key}'s watchers don't \
             include them afterwards. Check {key} in Jira."
        ))),
        (false, true) => Err(Failure::Message(format!(
            "Jira accepted removing {who} from {key}'s watchers, but they are still listed \
             afterwards. Check {key} in Jira."
        ))),
    }
}

/// `ENG-1 has 2 watchers:` and one line each, noting any Jira didn't list.
fn list(key: &str, watchers: &Watchers) -> String {
    let shown = watchers.watchers.len() as u64;
    let count = watchers.watch_count.max(shown);
    if count == 0 {
        return format!("Nobody is watching {key}.");
    }
    let noun = if count == 1 { "watcher" } else { "watchers" };
    let mut text = format!("{key} has {count} {noun}:");
    for user in &watchers.watchers {
        text.push_str(&format!(
            "\n- {} (account ID {})",
            summary::person(Some(user), "Unknown"),
            user.account_id
        ));
    }
    if count > shown {
        text.push_str(&format!(
            "\n({} more this account can't see.)",
            count - shown
        ));
    }
    text
}
