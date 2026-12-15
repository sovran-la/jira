//! The 0.2 fields on `jira_create` and `jira_edit` against the real site:
//! priority and due date are set, changed and cleared, and each is read
//! back. A field the project doesn't use (a team-managed project has no
//! components or fix versions) is refused before anything is written.

use crate::support::{Live, ok, record_created, text};
use serde_json::{Value, json};

#[test]
fn test_priority_and_due_date_on_create_view_and_edit() {
    let Some(live) = Live::start("fields priority due") else {
        return;
    };
    let (key, reply) = live.create(json!({
        "summary": live.summary("priority and due date"),
        "priority": "high",
        "due_date": "2027-01-15",
    }));
    assert!(
        reply.contains(", with priority (High), due date (2027-01-15)"),
        "{reply}"
    );
    let fields = live.issue(&key, "priority,duedate")["fields"].clone();
    assert_eq!(fields["priority"]["name"], "High");
    assert_eq!(fields["duedate"], "2027-01-15");

    let view = ok(live.call("jira_view", json!({"key": key, "comments": 0})));
    assert!(view.contains("| Priority: High\n"), "{view}");
    assert!(view.contains("\nDue: 2027-01-15\n"), "{view}");

    let reply = ok(live.call(
        "jira_edit",
        json!({"key": key, "priority": "Low", "due_date": "2027-02-28"}),
    ));
    assert!(reply.contains("priority (Low)"), "{reply}");
    assert!(reply.contains("due date (2027-02-28)"), "{reply}");
    let fields = live.issue(&key, "priority,duedate")["fields"].clone();
    assert_eq!(fields["priority"]["name"], "Low");
    assert_eq!(fields["duedate"], "2027-02-28");

    let reply = ok(live.call("jira_edit", json!({"key": key, "due_date": "none"})));
    assert!(reply.contains("due date (cleared)"), "{reply}");
    assert_eq!(
        live.issue(&key, "duedate")["fields"]["duedate"],
        Value::Null
    );
    let view = ok(live.call("jira_view", json!({"key": key, "comments": 0})));
    assert!(!view.contains("\nDue: "), "{view}");
}

#[test]
fn test_assignee_me_then_none_unassigns() {
    let Some(live) = Live::start("fields unassign") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("unassign"), "assignee": "me"}));
    assert!(live.issue(&key, "assignee")["fields"]["assignee"]["accountId"].is_string());
    let reply = ok(live.call("jira_edit", json!({"key": key, "assignee": "none"})));
    assert!(reply.contains("assignee (unassigned)"), "{reply}");
    assert_eq!(
        live.issue(&key, "assignee")["fields"]["assignee"],
        Value::Null
    );
}

#[test]
fn test_an_unknown_priority_lists_the_allowed_ones_and_changes_nothing() {
    let Some(live) = Live::start("fields bad priority") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("bad priority")}));
    let before = live.issue(&key, "priority")["fields"]["priority"].clone();
    let result = live.call("jira_edit", json!({"key": key, "priority": "Urgent-ish"}));
    let message = text(&result);
    assert!(result.is_error, "{message}");
    assert!(
        message.contains("no priority is named \"Urgent-ish\""),
        "{message}"
    );
    assert!(
        message.contains("\n- "),
        "lists the allowed values: {message}"
    );
    assert_eq!(live.issue(&key, "priority")["fields"]["priority"], before);
}

#[test]
fn test_an_impossible_due_date_is_refused() {
    let Some(live) = Live::start("fields bad due") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("bad due date")}));
    for date in ["2027-02-30", "next friday", "2027-1-5"] {
        let result = live.call("jira_edit", json!({"key": key, "due_date": date}));
        assert!(result.is_error, "{date}: {}", text(&result));
    }
    assert_eq!(
        live.issue(&key, "duedate")["fields"]["duedate"],
        Value::Null
    );
}

/// Components and fix versions: set and read back where the project uses
/// them; refused, with nothing written, where it doesn't.
#[test]
fn test_components_and_fix_versions_or_the_projects_refusal() {
    let Some(live) = Live::start("fields components") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("components target")}));
    let editable = live.get(&sovran_jira::jira::Request::get(format!(
        "/rest/api/3/issue/{key}/editmeta"
    )))["fields"]
        .clone();
    for (arg, field, said) in [
        ("components", "components", "components"),
        ("fix_versions", "fixVersions", "fix versions"),
    ] {
        let allowed = editable[field]["allowedValues"].as_array().cloned();
        match allowed.as_deref().and_then(<[Value]>::first) {
            Some(first) => {
                let name = first["name"].as_str().unwrap();
                let reply = ok(live.call("jira_edit", json!({"key": key, arg: [name]})));
                assert!(reply.contains(&format!("{said} ({name})")), "{reply}");
                let stored = live.issue(&key, field)["fields"][field].clone();
                assert_eq!(stored[0]["name"], name, "{field}");
                let reply = ok(live.call("jira_edit", json!({"key": key, arg: []})));
                assert!(reply.contains(&format!("{said} (cleared)")), "{reply}");
                assert_eq!(live.issue(&key, field)["fields"][field], json!([]));
            }
            None => {
                let result = live.call("jira_edit", json!({"key": key, arg: ["Anything"]}));
                let message = text(&result);
                assert!(result.is_error, "{message}");
                assert!(
                    message.contains(&format!("doesn't use {said}"))
                        || message.contains(&format!("Jira offers no {}", &said[..said.len() - 1])),
                    "{message}"
                );
                // On create the refusal comes before the issue is made.
                let summary = live.summary("must not exist");
                let result = live.call(
                    "jira_create",
                    json!({"summary": summary, arg: ["Anything"]}),
                );
                let reply = text(&result);
                assert!(
                    record_created(&live.cleanup, "jira_create", &reply).is_none(),
                    "{reply}"
                );
                assert!(result.is_error, "{reply}");
            }
        }
    }
}
