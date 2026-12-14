//! A wrong token, against the real site. Jira Cloud answers only `/myself`
//! with a 401; other endpoints serve the request as an anonymous user (a 404
//! "does not exist", or a 200 with nothing in it) and flag it with
//! `X-Seraph-LoginReason: AUTHENTICATED_FAILED`. Every tool must still give
//! the "rerun install" reply, not marked as an error, and send no write that
//! could land.

use crate::support::{Live, call, created_key, ok, text};
use serde_json::json;
use sovran_jira::jira::{ErrorKind, TOKEN_REJECTED};

/// Not anyone's token.
const WRONG_TOKEN: &str = "sovran-jira-live-deliberately-wrong-token";

#[test]
fn test_a_wrong_token_is_the_rerun_install_reply_from_every_tool() {
    let Some(live) = Live::start("wrong token") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("wrong token target")}));
    let (other, _) = live.create(json!({"summary": live.summary("wrong token other")}));
    let (context, client) = live.context_with_token(WRONG_TOKEN);

    let err = client.myself().expect_err("a wrong token must not sign in");
    assert_eq!(err.kind, ErrorKind::Unauthorized);

    let calls = [
        (
            "jira_search",
            json!({"jql": format!("project = {}", live.project)}),
        ),
        ("jira_view", json!({"key": key})),
        (
            "jira_create",
            json!({"summary": live.summary("must not exist")}),
        ),
        (
            "jira_edit",
            json!({"key": key, "summary": live.summary("must not change")}),
        ),
        ("jira_comment", json!({"key": key, "body": "must not land"})),
        (
            "jira_link",
            json!({"from": key, "relation": "blocks", "to": other}),
        ),
        ("jira_transition", json!({"key": key})),
        ("jira_transition", json!({"key": key, "to": "Done"})),
    ];
    for (name, args) in calls {
        let result = call(name, args, &context);
        let reply = text(&result);
        // Should a create ever get through, it is still this run's to delete.
        if let Some(created) = created_key(&reply) {
            live.cleanup.record(&created);
        }
        assert!(!result.is_error, "{name}: {reply}");
        assert_eq!(reply, TOKEN_REJECTED, "{name}");
    }

    // Nothing the wrong token tried took effect.
    let fields = live.issue(&key, "summary,comment,issuelinks")["fields"].clone();
    assert_eq!(
        fields["summary"],
        live.summary("wrong token target").as_str()
    );
    assert_eq!(fields["comment"]["total"], 0);
    assert_eq!(fields["issuelinks"], json!([]));
    let view = ok(live.call("jira_view", json!({"key": key, "comments": 0})));
    assert!(view.starts_with(&format!("{key}: ")), "{view}");
}
