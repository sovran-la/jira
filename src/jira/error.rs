//! One error type for every Jira call, carrying what was being attempted so
//! the message reads "creating the issue: ..." rather than a bare status.

use super::transport::{Response, TransportError};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

/// What a 401 means to the user, in the one place it is written. Tools return
/// it the same way as the "not set up" reply: an instruction to relay.
pub const TOKEN_REJECTED: &str = "Jira rejected the saved API token, or it has expired. \
Ask the user to run sovran_jira install in a terminal to replace it, then try again.";

/// What a 403 means to the user.
pub const FORBIDDEN: &str = "the account lacks permission for that issue or project";

/// A Jira call that didn't produce what was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// What was being attempted, e.g. `"creating the issue"`.
    pub action: String,
    pub kind: ErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// No response arrived; see [`TransportError`].
    Unreachable(TransportError),
    /// 401: the email and token don't match, or the token has expired.
    Unauthorized,
    /// 403. Jira's own `errorMessages`, if it sent any, are kept.
    Forbidden { error_messages: Vec<String> },
    /// 404. Jira's own `errorMessages`, if it sent any, are kept.
    NotFound { error_messages: Vec<String> },
    /// 429 twice: once before waiting `waited`, once after.
    RateLimited { waited: Duration },
    /// Any other non-2xx, with Jira's `errorMessages` and `errors` as written.
    /// A body that isn't Jira's error JSON lands, trimmed and shortened, as
    /// the only entry of `error_messages`.
    Jira {
        status: u16,
        error_messages: Vec<String>,
        errors: BTreeMap<String, String>,
    },
    /// A 2xx whose body wasn't the expected shape.
    Decode(String),
}

impl Error {
    pub fn new(action: impl Into<String>, kind: ErrorKind) -> Self {
        Self {
            action: action.into(),
            kind,
        }
    }

    /// Map a non-2xx response (other than a 429, which [`super::Client`]
    /// handles) to an error.
    pub(crate) fn from_status(action: &str, response: &Response) -> Self {
        let body = JiraErrorBody::parse(response);
        let kind = match response.status {
            401 => ErrorKind::Unauthorized,
            403 => ErrorKind::Forbidden {
                error_messages: body.error_messages,
            },
            404 => ErrorKind::NotFound {
                error_messages: body.error_messages,
            },
            status => ErrorKind::Jira {
                status,
                error_messages: body.error_messages,
                errors: body.errors,
            },
        };
        Self::new(action, kind)
    }
}

/// Longest slice of a non-JSON error body kept in a message.
const SNIPPET_CHARS: usize = 200;

/// Jira's error JSON: `{"errorMessages": [...], "errors": {"field": "..."}}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JiraErrorBody {
    #[serde(default)]
    error_messages: Vec<String>,
    #[serde(default)]
    errors: BTreeMap<String, String>,
}

impl JiraErrorBody {
    fn parse(response: &Response) -> Self {
        if let Ok(body) = serde_json::from_slice::<Self>(&response.body) {
            return body;
        }
        let text = response.text();
        let text = text.trim();
        let mut body = Self::default();
        if !text.is_empty() {
            let mut snippet: String = text.chars().take(SNIPPET_CHARS).collect();
            if text.chars().count() > SNIPPET_CHARS {
                snippet.push_str("...");
            }
            body.error_messages.push(snippet);
        }
        body
    }
}

/// `msg1; msg2; field: msg3`, or `None` when there is nothing.
fn joined(error_messages: &[String], errors: &BTreeMap<String, String>) -> Option<String> {
    let parts: Vec<String> = error_messages
        .iter()
        .cloned()
        .chain(errors.iter().map(|(field, msg)| format!("{field}: {msg}")))
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let none = BTreeMap::new();
        match self {
            Self::Unreachable(err) => write!(f, "couldn't reach Jira ({err})"),
            Self::Unauthorized => f.write_str(TOKEN_REJECTED),
            Self::Forbidden { error_messages } => match joined(error_messages, &none) {
                Some(said) => write!(f, "{FORBIDDEN} (Jira said: {said})"),
                None => f.write_str(FORBIDDEN),
            },
            Self::NotFound { error_messages } => match joined(error_messages, &none) {
                Some(said) => f.write_str(&said),
                None => f.write_str("Jira says it doesn't exist (404)"),
            },
            Self::RateLimited { waited } => write!(
                f,
                "Jira is rate-limiting requests and still refused after a {}s wait; \
                 try again in a minute",
                waited.as_secs()
            ),
            Self::Jira {
                status,
                error_messages,
                errors,
            } => match joined(error_messages, errors) {
                Some(said) => write!(f, "Jira returned {status}: {said}"),
                None => write!(f, "Jira returned {status} with no error message"),
            },
            Self::Decode(message) => {
                write!(
                    f,
                    "Jira's response wasn't in the expected shape ({message})"
                )
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.action, self.kind)
    }
}

impl std::error::Error for Error {}
