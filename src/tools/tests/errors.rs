//! How Jira failures come back, for every tool: 401 is the non-error rerun
//! message, 403 the permission message, the rest errors prefixed with what
//! was being attempted.

use super::{call, err, ok, ready, valid_args};
use crate::jira::fake::FakeJira;
use crate::jira::{
    FORBIDDEN, MAYBE_APPLIED_ANONYMOUSLY, Method, Response, TOKEN_REJECTED, TransportError,
};
use crate::tools::TOOL_NAMES;
use serde_json::json;

/// The first request each tool sends with [`valid_args`], and the action its
/// error is prefixed with.
pub(super) fn first_call(name: &str) -> (Method, &'static str, String) {
    let (method, path, action) = match name {
        "jira_search" => (Method::Get, "/rest/api/3/search/jql", "searching issues"),
        "jira_view" => (Method::Get, "/rest/api/3/issue/ENG-1", "reading ENG-1"),
        "jira_create" => (
            Method::Get,
            "/rest/api/3/issue/createmeta/ENG/issuetypes",
            "listing ENG's issue types",
        ),
        "jira_edit" => (Method::Put, "/rest/api/3/issue/ENG-1", "updating ENG-1"),
        "jira_comment" => (
            Method::Post,
            "/rest/api/3/issue/ENG-1/comment",
            "commenting on ENG-1",
        ),
        "jira_link" => (
            Method::Get,
            "/rest/api/3/issueLinkType",
            "listing the link types",
        ),
        "jira_transition" => (
            Method::Get,
            "/rest/api/3/issue/ENG-1/transitions",
            "listing ENG-1's transitions",
        ),
        "jira_watch" => (
            Method::Get,
            "/rest/api/3/issue/ENG-1/watchers",
            "listing ENG-1's watchers",
        ),
        "jira_attach" => {
            let resolved = std::fs::canonicalize(super::FIXTURE).expect("fixture");
            let action = format!("attaching {} to ENG-1", resolved.display());
            return (Method::Post, "/rest/api/3/issue/ENG-1/attachments", action);
        }
        "jira_attachment" => (
            Method::Get,
            "/rest/api/3/issue/ENG-1",
            "listing ENG-1's attachments",
        ),
        "jira_delete" => (Method::Get, "/rest/api/3/issue/ENG-1", "reading ENG-1"),
        other => panic!("{other}"),
    };
    (method, path, action.to_string())
}

#[test]
fn test_401_is_the_rerun_install_reply_not_an_error() {
    for name in TOOL_NAMES {
        let fake = FakeJira::new();
        let (method, path, _) = first_call(name);
        fake.on(method, path).reply(401, json!({}));
        assert_eq!(
            ok(call(name, valid_args(name), &ready(&fake))),
            TOKEN_REJECTED,
            "{name}"
        );
        assert_eq!(fake.requests().len(), 1, "{name}");
        fake.assert_done();
    }
}

/// Jira Cloud serves a wrong token as an anonymous user: a 404 or an empty
/// 200 marked `X-Seraph-LoginReason: AUTHENTICATED_FAILED` (seen live). Every
/// tool must give the rerun reply, not "doesn't exist" or "no issues". A 200
/// to a tool whose first call is a write also says the write may have landed.
#[test]
fn test_a_failed_login_answered_as_anonymous_is_the_rerun_reply() {
    for status in [200, 404] {
        for name in TOOL_NAMES {
            let fake = FakeJira::new();
            let (method, path, action) = first_call(name);
            fake.on(method, path).respond(
                Response::json(status, &json!({"issues": [], "isLast": true}))
                    .header("X-Seraph-LoginReason", "AUTHENTICATED_FAILED"),
            );
            let expected = if status == 200 && method != Method::Get {
                format!("{action}: {TOKEN_REJECTED} {MAYBE_APPLIED_ANONYMOUSLY}")
            } else {
                TOKEN_REJECTED.to_string()
            };
            assert_eq!(
                ok(call(name, valid_args(name), &ready(&fake))),
                expected,
                "{name} {status}"
            );
            assert_eq!(fake.requests().len(), 1, "{name} {status}");
        }
    }
}

#[test]
fn test_403_is_the_permission_error() {
    for name in TOOL_NAMES {
        let fake = FakeJira::new();
        let (method, path, action) = first_call(name);
        fake.on(method, path).reply(403, json!({}));
        let message = err(call(name, valid_args(name), &ready(&fake)));
        assert_eq!(message, format!("{action}: {FORBIDDEN}"), "{name}");
    }
}

#[test]
fn test_404_reports_jiras_message_under_the_action() {
    for name in TOOL_NAMES {
        let fake = FakeJira::new();
        let (method, path, action) = first_call(name);
        fake.on(method, path)
            .reply(404, json!({"errorMessages": ["Issue does not exist"]}));
        let message = err(call(name, valid_args(name), &ready(&fake)));
        assert_eq!(message, format!("{action}: Issue does not exist"), "{name}");
    }
}

#[test]
fn test_400_reports_error_messages_and_errors_as_written() {
    for name in TOOL_NAMES {
        let fake = FakeJira::new();
        let (method, path, action) = first_call(name);
        fake.on(method, path).reply(
            400,
            json!({"errorMessages": ["Bad request"], "errors": {"summary": "too long"}}),
        );
        let message = err(call(name, valid_args(name), &ready(&fake)));
        assert_eq!(
            message,
            format!("{action}: Jira returned 400: Bad request; summary: too long"),
            "{name}"
        );
    }
}

#[test]
fn test_transport_failure_says_jira_was_unreachable() {
    for name in TOOL_NAMES {
        let fake = FakeJira::new();
        let (method, path, action) = first_call(name);
        fake.on(method, path)
            .fail(TransportError::Connect("connection refused".into()));
        let message = err(call(name, valid_args(name), &ready(&fake)));
        assert_eq!(
            message,
            format!("{action}: couldn't reach Jira (could not connect: connection refused)"),
            "{name}"
        );
    }
}

#[test]
fn test_a_401_later_in_a_call_is_also_the_rerun_reply() {
    // jira_create's second request (the create itself) is rejected.
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/createmeta/ENG/issuetypes")
        .reply(200, json!({"issueTypes": [{"id": "1", "name": "Task"}]}));
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(401, json!({}));
    let reply = ok(call("jira_create", json!({"summary": "x"}), &ready(&fake)));
    assert_eq!(reply, TOKEN_REJECTED);
}
