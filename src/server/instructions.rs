//! The server's `instructions` at initialize: the configured projects with
//! keys and names, the default marked, so an agent can map "the SDK project"
//! to a key without a lookup. Or, when nothing works yet, what to tell the
//! user.

use super::context::{AppContext, Session};
use crate::jira::Request;
use crate::jira::types::ProjectPage;
use std::collections::BTreeMap;
use std::fmt::Write;

/// The instructions for `context`. With a session, makes one call for the
/// configured projects' names (see [`project_names`]); if it fails, the keys
/// are listed alone and the server still starts.
pub fn instructions(context: &AppContext) -> String {
    match context.session() {
        Ok(session) => ready(&session, project_names(&session)),
        Err(message) => format!(
            "The jira_* tools can't reach Jira from this computer yet; each one will reply \
             with the following until it's fixed. {message}"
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
    for key in &config.projects {
        let name = names.as_ref().and_then(|names| names.get(key));
        let _ = match name {
            Some(name) => write!(text, "- {key} - {name}"),
            None => write!(text, "- {key}"),
        };
        if *key == config.default_project {
            text.push_str(" (default)");
        }
        text.push('\n');
    }
    if names.is_none() {
        text.push_str(
            "(Project names couldn't be fetched when the server started; if the user names \
             a project you can't match to a key, ask which key they mean.)\n",
        );
    }
    let _ = write!(
        text,
        "When the user names a project, use its key from this list. A `project` argument \
         left out means {}. Issue keys look like {}-123. Descriptions and comments are \
         written and shown as markdown. Any tool takes raw: true to return Jira's JSON \
         instead of a summary.",
        config.default_project, config.default_project
    );
    text
}
