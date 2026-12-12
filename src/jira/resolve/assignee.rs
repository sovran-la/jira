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

/// The account ID for `input`: `me` (any case) through `/myself`, an account
/// ID as is (see [`is_account_id`]), anything else (an email or a display
/// name) through `GET /rest/api/3/user/search?query=`.
///
/// One search result is taken. Of several, the one whose display name or
/// email equals `input` (ignoring case) is taken if exactly one does; else
/// it's an error listing the candidates. None is an error too.
pub fn assignee(client: &Client, input: &str) -> Result<String, ResolveError> {
    let input = input.trim();
    if input.eq_ignore_ascii_case("me") {
        return Ok(client.myself()?.account_id);
    }
    if is_account_id(input) {
        return Ok(input.to_string());
    }
    let users: Vec<User> = client.json(
        &format!("looking up user {input:?}"),
        &Request::get("/rest/api/3/user/search")
            .query("query", input)
            .query("maxResults", USER_SEARCH_LIMIT.to_string()),
    )?;
    pick_user(input, users)
}

fn pick_user(input: &str, mut users: Vec<User>) -> Result<String, ResolveError> {
    match users.len() {
        0 => Err(ResolveError::Unresolved(format!(
            "no Jira user matches {input:?}; try their email or full display name"
        ))),
        1 => Ok(users.remove(0).account_id),
        _ => {
            let exact = |user: &&User| {
                user.display_name.eq_ignore_ascii_case(input)
                    || user
                        .email_address
                        .as_deref()
                        .is_some_and(|email| email.eq_ignore_ascii_case(input))
            };
            let mut exact_matches = users.iter().filter(exact);
            if let (Some(only), None) = (exact_matches.next(), exact_matches.next()) {
                return Ok(only.account_id.clone());
            }
            let candidates: Vec<String> = users.iter().map(describe_user).collect();
            Err(ResolveError::Unresolved(format!(
                "{input:?} matches more than one Jira user; pass one of their emails or \
                 account IDs instead:\n{}",
                candidates.join("\n")
            )))
        }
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
