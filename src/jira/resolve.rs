//! Turning what a person types into what Jira wants: an assignee into an
//! account ID, an issue type name into a type, and a link phrase like
//! `is blocked by` into a link type and which issue goes on which end.

use super::client::Client;
use super::error::Error;
use super::issues::{IssueLink, IssueRef, IssueType, LinkType};
use super::transport::Request;
use super::types::User;
use std::fmt;

#[cfg(test)]
mod tests;

/// Why a name couldn't be turned into what Jira wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    /// The lookup call itself failed.
    Jira(Error),
    /// The lookup worked but didn't settle on one answer; the message says
    /// why and lists what there is to choose from.
    Unresolved(String),
}

impl From<Error> for ResolveError {
    fn from(err: Error) -> Self {
        Self::Jira(err)
    }
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Jira(err) => err.fmt(f),
            Self::Unresolved(message) => f.write_str(message),
        }
    }
}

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

/// The issue type an issue gets when `type` isn't given and it has no parent.
pub const DEFAULT_ISSUE_TYPE: &str = "Task";

/// Pick the issue type to create in `project`, from `types` (that project's).
///
/// `requested` is matched by name, ignoring case and surrounding space, so
/// `sub-task` finds `Sub-Task`. Without a parent, `requested` defaults to
/// [`DEFAULT_ISSUE_TYPE`] and must not be a sub-task type. With a parent,
/// the issue is a sub-task: `requested` must be a sub-task type, and when it
/// isn't given the project's only sub-task type is used (several is an error
/// asking which).
pub fn issue_type<'a>(
    types: &'a [IssueType],
    requested: Option<&str>,
    has_parent: bool,
    project: &str,
) -> Result<&'a IssueType, String> {
    let names = |subtask: Option<bool>| {
        let names: Vec<&str> = types
            .iter()
            .filter(|t| subtask.is_none_or(|s| t.subtask == s))
            .map(|t| t.name.as_str())
            .collect();
        if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        }
    };
    let requested = match requested.map(str::trim) {
        Some(name) => name,
        None if has_parent => {
            let subtasks: Vec<&IssueType> = types.iter().filter(|t| t.subtask).collect();
            return match subtasks.as_slice() {
                [only] => Ok(only),
                [] => Err(format!(
                    "{project} has no sub-task issue type, so an issue there can't have a \
                     parent. Issue types in {project}: {}",
                    names(None)
                )),
                _ => Err(format!(
                    "{project} has more than one sub-task issue type; pass `type` as one \
                     of: {}",
                    names(Some(true))
                )),
            };
        }
        None => DEFAULT_ISSUE_TYPE,
    };
    let Some(found) = types
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(requested))
    else {
        return Err(format!(
            "{project} has no issue type named {requested:?}. Issue types in {project}: {}",
            names(None)
        ));
    };
    match (has_parent, found.subtask) {
        (true, false) => Err(format!(
            "{:?} isn't a sub-task type, so it can't have a parent. Sub-task types in \
             {project}: {}",
            found.name,
            names(Some(true))
        )),
        (false, true) => Err(format!(
            "{:?} is a sub-task type, so it needs `parent` (the issue it belongs under)",
            found.name
        )),
        _ => Ok(found),
    }
}

/// Which of a link type's two phrases a relation used, and so which way a
/// link entry reads from the issue that shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The type's `outward` phrase: `X blocks Y`.
    Outward,
    /// The type's `inward` phrase: `X is blocked by Y`.
    Inward,
}

/// A link phrase resolved against Jira's link types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub link_type: LinkType,
    pub direction: Direction,
}

impl Relation {
    /// The phrase as the type writes it, e.g. `is blocked by`.
    pub fn phrase(&self) -> &str {
        phrase(&self.link_type, self.direction)
    }

    /// Whether both phrases are the same (`relates to`), so either direction
    /// reads the same and neither is wrong.
    pub fn is_symmetric(&self) -> bool {
        self.link_type
            .inward
            .trim()
            .eq_ignore_ascii_case(self.link_type.outward.trim())
    }
}

/// `link_type`'s phrase for `direction`.
pub fn phrase(link_type: &LinkType, direction: Direction) -> &str {
    match direction {
        Direction::Outward => &link_type.outward,
        Direction::Inward => &link_type.inward,
    }
}

/// Match `relation` (ignoring case and surrounding space) against every
/// type's inward and outward phrase. A phrase both sides of one type share
/// (`relates to`) resolves as outward. Several types matching, or none, is an
/// error that lists them, or every phrase there is.
pub fn relation(types: &[LinkType], relation: &str) -> Result<Relation, String> {
    let wanted = relation.trim();
    let matches = |phrase: &str| phrase.trim().eq_ignore_ascii_case(wanted);
    let found: Vec<Relation> = types
        .iter()
        .filter_map(|t| {
            let direction = if matches(&t.outward) {
                Direction::Outward
            } else if matches(&t.inward) {
                Direction::Inward
            } else {
                return None;
            };
            Some(Relation {
                link_type: t.clone(),
                direction,
            })
        })
        .collect();
    let describe = |t: &LinkType| format!("- {:?} / {:?} ({})", t.outward, t.inward, t.name);
    match found.as_slice() {
        [only] => Ok(only.clone()),
        [] => {
            let all: Vec<String> = types.iter().map(describe).collect();
            Err(format!(
                "no link type has the phrase {wanted:?}. The phrases this site has \
                 (outward / inward):\n{}",
                all.join("\n")
            ))
        }
        several => {
            let listed: Vec<String> = several.iter().map(|r| describe(&r.link_type)).collect();
            Err(format!(
                "{wanted:?} matches more than one link type; this tool can't tell which \
                 is meant:\n{}",
                listed.join("\n")
            ))
        }
    }
}

/// Which issue goes in `inwardIssue` and which in `outwardIssue` of
/// `POST /rest/api/3/issueLink`, for "`from` <phrase> `to`".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkEnds<'a> {
    pub inward_issue: &'a str,
    pub outward_issue: &'a str,
}

/// THE direction mapping, and the one place it is written.
///
/// On issue X, a link entry whose other end is in `outwardIssue` reads
/// "X <outward> Y"; one in `inwardIssue` reads "X <inward> Y" (see
/// [`reading`]). So for "`from` blocks `to`" (outward), `to` must be the
/// link's `outwardIssue` and `from` its `inwardIssue`; for "`from` is
/// blocked by `to`" (inward), the reverse.
///
/// This is reasoned from Jira's docs, which is exactly how `acli` got it
/// backwards. It must be pinned by the live suite against a real Jira before
/// a release; until then `jira_link` reads every link back and reports a
/// mismatch rather than trusting this.
pub fn link_ends<'a>(direction: Direction, from: &'a str, to: &'a str) -> LinkEnds<'a> {
    match direction {
        Direction::Outward => LinkEnds {
            inward_issue: from,
            outward_issue: to,
        },
        Direction::Inward => LinkEnds {
            inward_issue: to,
            outward_issue: from,
        },
    }
}

/// How `entry`, on the issue that lists it, reads: the direction of its
/// phrase and the issue at the other end. `None` when Jira set neither end.
pub fn reading(entry: &IssueLink) -> Option<(Direction, &IssueRef)> {
    match (&entry.outward_issue, &entry.inward_issue) {
        (Some(other), _) => Some((Direction::Outward, other)),
        (None, Some(other)) => Some((Direction::Inward, other)),
        (None, None) => None,
    }
}
