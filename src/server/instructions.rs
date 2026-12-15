//! The server's `instructions` at initialize: the configured projects with
//! keys and names, the default marked, so an agent can map "the SDK project"
//! to a key without a lookup. Or, when nothing works yet, what to tell the
//! user.

use super::context::{AppContext, Session};
use super::stale::Described;
use crate::config::Config;
use crate::jira::Request;
use crate::jira::types::ProjectPage;
use std::collections::BTreeMap;
use std::fmt::Write;

/// The instructions for `context`. With a session, makes one call for the
/// configured projects' names (see [`project_names`]); if it fails, the keys
/// are listed alone and the server still starts.
pub fn instructions(context: &AppContext) -> String {
    described_instructions(context).0
}

/// [`instructions`], and what they described: `None` when they say nothing
/// works yet. From one read of the setup, so the two can't disagree.
pub(super) fn described_instructions(context: &AppContext) -> (String, Option<Described>) {
    match context.session() {
        Ok(session) => (
            ready(&session, project_names(&session)),
            Some(Described::of(&session.config)),
        ),
        Err(message) => (
            format!(
                "The jira_* tools can't reach Jira from this computer yet; each one will \
                 reply with the following until it's fixed. {message}"
            ),
            None,
        ),
    }
}

/// `GET /rest/api/3/project/search?keys=ENG&keys=OPS&maxResults=2`: names
/// for exactly the configured keys, filtered by Jira. `None` when the call
/// fails for any reason (offline, 401, a 429). `serve` gives this call a
/// client bounded by [`super::STARTUP_TIMEOUT`] (see
/// [`super::startup_instructions`]). A 429 isn't waited out here:
/// startup shouldn't stall on a name lookup, so the client's one retry goes
/// out at once.
pub fn project_names(session: &Session) -> Option<BTreeMap<String, String>> {
    let keys = &session.config.projects;
    let mut request = Request::get("/rest/api/3/project/search");
    for key in keys {
        request = request.query("keys", key.as_str());
    }
    let request = request.query("maxResults", keys.len().to_string());
    let client = session.client.clone().with_sleep(|_| {});
    match client.json::<ProjectPage>("looking up the configured projects' names", &request) {
        Ok(page) => Some(page.values.into_iter().map(|p| (p.key, p.name)).collect()),
        Err(err) => {
            eprintln!("{err}; listing project keys without names");
            None
        }
    }
}

fn ready(session: &Session, names: Option<BTreeMap<String, String>>) -> String {
    let config = &session.config;
    let mut text = format!(
        "Jira Cloud at {} through the jira_* tools. The user's regular projects \
         (key - name):\n",
        config.site
    );
    text.push_str(&project_list(
        config,
        names.as_ref(),
        "when the server started",
    ));
    let _ = write!(
        text,
        "{} Issue keys look like {}-123. Descriptions and comments are written and shown \
         as markdown. Any tool takes raw: true to return Jira's JSON instead of a summary.",
        use_keys(config),
        config.default_project
    );
    text
}

/// One `- KEY - Name` line per configured project, the default marked, a key
/// Jira didn't name listed alone. Without `names`, a last line says they
/// couldn't be fetched `when`.
pub(super) fn project_list(
    config: &Config,
    names: Option<&BTreeMap<String, String>>,
    when: &str,
) -> String {
    let mut text = String::new();
    for key in &config.projects {
        let _ = match names.and_then(|names| names.get(key)) {
            Some(name) => write!(text, "- {key} - {name}"),
            None => write!(text, "- {key}"),
        };
        if *key == config.default_project {
            text.push_str(" (default)");
        }
        text.push('\n');
    }
    if names.is_none() {
        let _ = writeln!(
            text,
            "(Project names couldn't be fetched {when}; if the user names a project you \
             can't match to a key, ask which key they mean.)"
        );
    }
    text
}

/// How to use the list [`project_list`] wrote.
pub(super) fn use_keys(config: &Config) -> String {
    format!(
        "When the user names a project, use its key from this list. A `project` argument \
         left out means {}.",
        config.default_project
    )
}
