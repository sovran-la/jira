//! The `jira_*` tools: search, view, create, edit, comment, link,
//! transition, watch, attach, attachment and delete, plus the "not set up"
//! gate and the shared compact summaries. A delete is confirmed by the user
//! through [`confirm`], never by the model, and so is deleting an attachment.
//!
//! Every tool runs through [`run`]: the gate first (no request when nothing is
//! set up), then its arguments, then its work. A tool's work returns the text
//! to show or a [`Failure`], and [`Failure::into_result`] is the one place
//! errors become results: a failed sign-in (a 401, a CAPTCHA lockout, or a
//! write Jira may have run anonymously) is a non-error instruction to relay,
//! and everything else is an `isError` result prefixed with what was
//! attempted.

mod args;
mod attach;
mod attachment;
mod comment;
pub mod confirm;
mod create;
mod delete;
mod download;
mod edit;
mod fields;
mod files;
pub mod gate;
mod link;
mod protect;
mod search;
pub mod summary;
mod transition;
mod view;
mod watch;

#[cfg(test)]
mod tests;

pub use attach::AttachTool;
pub use attachment::AttachmentTool;
pub use comment::CommentTool;
pub use create::CreateTool;
pub use delete::DeleteTool;
pub use edit::EditTool;
pub use link::LinkTool;
pub use search::SearchTool;
pub use transition::TransitionTool;
pub use view::ViewTool;
pub use watch::WatchTool;

use crate::jira::resolve::ResolveError;
use crate::jira::{Error, ErrorKind};
use crate::server::{AppContext, Session};
use serde::de::DeserializeOwned;
use serde_json::Value;
use sml_mcps::{CallToolResult, Content, Server};

/// Every tool this server advertises, in the order [`register_all`] adds them.
pub const TOOL_NAMES: [&str; 11] = [
    "jira_search",
    "jira_view",
    "jira_create",
    "jira_edit",
    "jira_comment",
    "jira_link",
    "jira_transition",
    "jira_watch",
    "jira_attach",
    "jira_attachment",
    "jira_delete",
];

/// The tools that can delete, and so carry `destructiveHint`.
pub const DESTRUCTIVE: [&str; 2] = ["jira_attachment", "jira_delete"];

/// Register every tool in [`TOOL_NAMES`] on `server`.
pub fn register_all(server: &mut Server<AppContext>) -> sml_mcps::Result<()> {
    server.add_tool(SearchTool)?;
    server.add_tool(ViewTool)?;
    server.add_tool(CreateTool)?;
    server.add_tool(EditTool)?;
    server.add_tool(CommentTool)?;
    server.add_tool(LinkTool)?;
    server.add_tool(TransitionTool)?;
    server.add_tool(WatchTool)?;
    server.add_tool(AttachTool)?;
    server.add_tool(AttachmentTool::default())?;
    server.add_tool(DeleteTool)?;
    Ok(())
}

/// Why a tool didn't do what was asked.
#[derive(Debug)]
pub(crate) enum Failure {
    /// A Jira call failed; its message already says what was being attempted.
    Jira(Error),
    /// Anything else: bad arguments, a name that didn't resolve, a read-back
    /// that didn't confirm.
    Message(String),
}

impl From<Error> for Failure {
    fn from(err: Error) -> Self {
        Self::Jira(err)
    }
}

impl From<ResolveError> for Failure {
    fn from(err: ResolveError) -> Self {
        match err {
            ResolveError::Jira(err) => Self::Jira(err),
            ResolveError::Unresolved(message) => Self::Message(message),
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl Failure {
    /// A failed sign-in is an instruction to relay, not marked as an error,
    /// like the gate: a 401 is [`crate::jira::TOKEN_REJECTED`] and a CAPTCHA
    /// lockout [`crate::jira::SIGN_IN_LOCKED`], as they stand. A write Jira
    /// may have run anonymously keeps its action, so the reply names what to
    /// check. Everything else is an error result.
    pub(crate) fn into_result(self) -> CallToolResult {
        match self {
            Self::Jira(Error {
                kind: kind @ (ErrorKind::Unauthorized | ErrorKind::SignInLocked),
                ..
            }) => CallToolResult::text(kind.to_string()),
            Self::Jira(
                err @ Error {
                    kind: ErrorKind::AppliedAnonymously { .. },
                    ..
                },
            ) => CallToolResult::text(err.to_string()),
            Self::Jira(err) => CallToolResult::error(err.to_string()),
            Self::Message(message) => CallToolResult::error(message),
        }
    }
}

/// What a tool's work produces: the text to show, or why not.
pub(crate) type Outcome = Result<String, Failure>;

/// Gate, parse `args` as `A`, then `work`. The gate comes first (and reads
/// the setup from disk afresh, see [`AppContext::session`]), so a tool that
/// isn't set up sends nothing whatever it was given.
///
/// A successful reply built from a setup the agent's instructions don't
/// describe carries [`AppContext::setup_note`] as a second text block, so
/// the reply's own text (JSON with `raw`) is unchanged.
pub(crate) fn run<A: DeserializeOwned>(
    tool: &str,
    args: Value,
    context: &AppContext,
    work: impl FnOnce(&Session, A) -> Outcome,
) -> CallToolResult {
    let session = match context.session() {
        Ok(session) => session,
        Err(message) => return CallToolResult::text(message),
    };
    let outcome = args::parse::<A>(tool, args).and_then(|args| work(&session, args));
    match outcome {
        Ok(text) => match context.setup_note(&session) {
            Some(note) => CallToolResult::content([Content::text(text), Content::text(note)]),
            None => CallToolResult::text(text),
        },
        Err(failure) => failure.into_result(),
    }
}
