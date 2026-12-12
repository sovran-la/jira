//! Assignee lookups: `me`, an account ID, an email or a display name.

use super::ResolveError;
use crate::jira::Request;
use crate::jira::client::Client;
use crate::jira::types::User;

/// How many `user/search` results are asked for: enough to list the
/// candidates of an ambiguous name, no more.
pub const USER_SEARCH_LIMIT: usize = 10;

/// Whether `input` is a Jira Cloud account ID, passed through unlooked-up.
///
/// Two shapes exist: 24 hex digits (`5b10ac8d82e05b22cc7d4ef5`), and a
/// numeric prefix, a colon and a UUID
/// (`557058:f58131cb-b67d-43c7-b30d-6b58d40bd077`). Hex is accepted in either
/// case. Nothing a person would type as a name or email has either shape.
pub fn is_account_id(input: &str) -> bool {
    let hex = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    if input.len() == 24 && hex(input) {
        return true;
    }
    let Some((prefix, uuid)) = input.split_once(':') else {
        return false;
    };
    let groups: Vec<&str> = uuid.split('-').collect();
    !prefix.is_empty()
        && prefix.bytes().all(|b| b.is_ascii_digit())
        && groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12])
        && groups.iter().all(|g| hex(g))
}

/// Who an assignee argument resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignee {
    pub account_id: String,
    /// `None` when an account ID was passed through without a lookup.
    pub display_name: Option<String>,
}

impl Assignee {
    /// The display name, or `account ID <id>` when none was looked up; for
    /// the tools' replies, so the agent sees who was assigned.
    pub fn describe(&self) -> String {
        match &self.display_name {
            Some(name) => name.clone(),
            None => format!("account ID {}", self.account_id),
        }
    }
}

impl From<User> for Assignee {
    fn from(user: User) -> Self {
        Self {
            account_id: user.account_id,
            display_name: Some(user.display_name),
        }
    }
}

/// Who `input` names: `me` (any case) through `/myself`, an account ID as
/// is (see [`is_account_id`]), anything else (an email or a display name)
/// through `GET /rest/api/3/user/search?query=`.
///
/// `user/search` matches prefixes, so a result is taken only when its
/// display name or email equals `input` (ignoring case), and only one does,
/// whether the search returned one user or several. A lone result is also
/// taken for a full email when Jira hides that user's email: Jira matched it
/// on the hidden address, and there is nothing to compare. Anything else is
/// an error listing the candidates, so the agent can retry with the exact
/// name, email or account ID.
pub fn assignee(client: &Client, input: &str) -> Result<Assignee, ResolveError> {
    let input = input.trim();
    if input.eq_ignore_ascii_case("me") {
        return Ok(client.myself()?.into());
    }
    if is_account_id(input) {
        return Ok(Assignee {
            account_id: input.to_string(),
            display_name: None,
        });
    }
    let users: Vec<User> = client.json(
        &format!("looking up user {input:?}"),
        &Request::get("/rest/api/3/user/search")
            .query("query", input)
            .query("maxResults", USER_SEARCH_LIMIT.to_string()),
    )?;
    pick_user(input, users).map(Assignee::from)
}

fn pick_user(input: &str, mut users: Vec<User>) -> Result<User, ResolveError> {
    let exact = |user: &User| {
        user.display_name.eq_ignore_ascii_case(input)
            || user
                .email_address
                .as_deref()
                .is_some_and(|email| email.eq_ignore_ascii_case(input))
    };
    let exact_matches: Vec<usize> = (0..users.len()).filter(|&i| exact(&users[i])).collect();
    if let [only] = exact_matches.as_slice() {
        return Ok(users.swap_remove(*only));
    }
    let candidates: Vec<String> = users.iter().map(describe_user).collect();
    let candidates = candidates.join("\n");
    match users.as_slice() {
        [] => Err(ResolveError::Unresolved(format!(
            "no Jira user matches {input:?}; try their email or full display name"
        ))),
        [only] if only.email_address.is_none() && is_full_email(input) => Ok(users.remove(0)),
        [_] => Err(ResolveError::Unresolved(format!(
            "no Jira user is exactly {input:?}; the only partial match is below. If that's \
             who is meant, pass their full display name, email or account ID:\n{candidates}"
        ))),
        _ => Err(ResolveError::Unresolved(format!(
            "{input:?} matches more than one Jira user; pass one of their emails or \
             account IDs instead:\n{candidates}"
        ))),
    }
}

/// `local@domain.tld`: a whole address, not a prefix of one.
fn is_full_email(input: &str) -> bool {
    match input.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.contains('@')
                && domain
                    .split_once('.')
                    .is_some_and(|(host, tld)| !host.is_empty() && !tld.is_empty())
        }
        None => false,
    }
}

/// `- Ada Lovelace <ada@acme.com> (account ID 5b10...)`.
fn describe_user(user: &User) -> String {
    let email = user
        .email_address
        .as_deref()
        .map(|email| format!(" <{email}>"))
        .unwrap_or_default();
    format!(
        "- {}{email} (account ID {})",
        user.display_name, user.account_id
    )
}
