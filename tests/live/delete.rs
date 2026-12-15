//! `jira_delete` against the real site, only ever on issues this test
//! created: refused without a confirmation dialog, kept when the stand-in
//! user declines, refused for an issue with sub-tasks unless they are
//! included, and deleted (Jira then answers 404) when the user says yes.

use crate::support::{Answer, Live, ok, text};
use serde_json::json;
use sovran_jira::jira::{ErrorKind, Request};

fn exists(live: &Live, key: &str) -> bool {
    let read = live.client.send(
        "live read",
        &Request::get(format!("/rest/api/3/issue/{key}")).query("fields", "summary"),
    );
    match read {
        Ok(_) => true,
        Err(err) if matches!(err.kind, ErrorKind::NotFound { .. }) => false,
        Err(err) => panic!("{err}"),
    }
}

#[test]
fn test_delete_only_when_the_user_says_yes() {
    let Some(live) = Live::start("delete") else {
        return;
    };
    let summary = live.summary("delete target");
    let (key, _) = live.create(json!({"summary": summary}));

    let reply = ok(live.call("jira_delete", json!({"key": key})));
    assert!(
        reply.starts_with("This client can't show a confirmation"),
        "{reply}"
    );
    assert!(exists(&live, &key));

    let no = Answer::no();
    let reply = ok(live.call_answering("jira_delete", json!({"key": key}), &no));
    assert_eq!(
        reply,
        format!("Nothing was deleted: the user declined. {key} is unchanged.")
    );
    assert_eq!(
        no.asked(),
        [format!(
            "Delete {key}, '{summary}' (Task)? This can't be undone."
        )]
    );
    assert!(exists(&live, &key));

    let reply = ok(live.call_answering("jira_delete", json!({"key": key}), &Answer::yes()));
    assert_eq!(
        reply,
        format!("Deleted {key}, '{summary}' (Task) (confirmed: Jira no longer finds {key}).")
    );
    assert!(!exists(&live, &key));
}

#[test]
fn test_sub_tasks_are_refused_unless_included() {
    let Some(live) = Live::start("delete subtasks") else {
        return;
    };
    let (parent, _) = live.create(json!({"summary": live.summary("delete parent")}));
    let (child, _) =
        live.create(json!({"summary": live.summary("delete child"), "parent": parent}));

    let yes = Answer::yes();
    let result = live.call_answering("jira_delete", json!({"key": parent}), &yes);
    let message = text(&result);
    assert!(result.is_error, "{message}");
    assert!(
        message.starts_with(&format!("{parent} has 1 sub-task")),
        "{message}"
    );
    assert!(
        yes.asked().is_empty(),
        "asked before refusing: {:?}",
        yes.asked()
    );
    assert!(exists(&live, &parent) && exists(&live, &child));

    let reply = ok(live.call_answering(
        "jira_delete",
        json!({"key": parent, "include_subtasks": true}),
        &yes,
    ));
    assert!(reply.contains(", and its 1 sub-task (confirmed"), "{reply}");
    assert!(
        yes.asked()[0].contains(", and its 1 sub-task? "),
        "{:?}",
        yes.asked()
    );
    assert!(!exists(&live, &parent));
    assert!(!exists(&live, &child));
}
