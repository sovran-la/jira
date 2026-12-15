//! Turning what a person types into what Jira wants: an assignee into an
//! account ID, an issue type name into a type, a priority, component or
//! version name into its ID, and a link phrase like `is blocked by` into a
//! link type and which issue goes on which end.
//!
//! The assignee, issue type and field lookups live in their own files; the
//! link relation, and the direction mapping the live suite must pin, is here.

mod assignee;
mod fields;
mod issue_type;

#[cfg(test)]
mod tests;

pub use assignee::{Assignee, USER_SEARCH_LIMIT, assignee, is_account_id};
pub use fields::{
    Allowed, CREATEMETA_PAGE, CREATEMETA_PAGES, FieldMeta, Label, createmeta, editmeta,
};
pub use issue_type::{DEFAULT_ISSUE_TYPE, issue_type};

use super::error::Error;
use super::issues::{IssueLink, IssueRef, LinkType};
use std::fmt;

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
/// This is the mapping `acli` gets backwards, so it is pinned against real
/// Jira Cloud by the live suite (`tests/live/links.rs`): after "X blocks Y",
/// X lists the link with `outwardIssue` Y and Y lists the same link ID with
/// `inwardIssue` X, in both phrasings.
///
/// `jira_link` reads the new link back through [`reading`]. That read-back
/// catches a wrong create mapping here (the POST disagreeing with how the
/// entry reads), but not a wrong model of the GET shape: if both were wrong
/// they would flip together. The live suite is what proves the model.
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
