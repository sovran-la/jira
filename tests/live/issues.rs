//! `jira_create`, `jira_view`, `jira_edit` and `jira_comment` against the
//! real site, each checked by reading the issue back from Jira.

use crate::support::{Live, ok};
use serde_json::{Value, json};
use sovran_jira::adf::adf_to_markdown;
use sovran_jira::jira::Request;

#[test]
fn test_create_plain_task() {
    let Some(live) = Live::start("create plain") else {
        return;
    };
    let summary = live.summary("plain task");
    let (key, reply) = live.create(json!({"summary": summary}));
    assert_eq!(
        reply,
        format!(
            "Created {key} (Task): {summary}\n{}/browse/{key}",
            live.site
        )
    );
    let issue = live.issue(&key, "summary,issuetype,project,description,parent");
    let fields = &issue["fields"];
    assert_eq!(fields["summary"], summary.as_str());
    assert_eq!(fields["issuetype"]["name"], "Task");
    assert_eq!(fields["project"]["key"], live.project.as_str());
    assert_eq!(fields["description"], Value::Null);
    assert_eq!(fields["parent"], Value::Null);
}

#[test]
fn test_create_with_markdown_description() {
    let Some(live) = Live::start("create markdown") else {
        return;
    };
    let markdown = "Some **bold** and `code`.\n\n- one\n- two";
    let (key, _) =
        live.create(json!({"summary": live.summary("markdown"), "description": markdown}));
    let issue = live.issue(&key, "description");
    let description = &issue["fields"]["description"];
    assert_eq!(description["type"], "doc");
    assert_eq!(
        description["content"][0]["content"][1],
        json!({"type": "text", "text": "bold", "marks": [{"type": "strong"}]})
    );
    assert_eq!(description["content"][1]["type"], "bulletList");
    assert_eq!(adf_to_markdown(description), markdown);
}

#[test]
fn test_create_subtask_under_a_parent() {
    let Some(live) = Live::start("create subtask") else {
        return;
    };
    let (parent, _) = live.create(json!({"summary": live.summary("parent")}));
    let summary = live.summary("child");
    let (child, reply) = live.create(json!({"summary": summary, "parent": parent}));
    assert!(
        reply.starts_with(&format!("Created {child} ("))
            && reply.contains(&format!(") under {parent}: {summary}")),
        "{reply}"
    );
    let fields = live.issue(&child, "parent,issuetype")["fields"].clone();
    assert_eq!(fields["parent"]["key"], parent.as_str());
    assert_eq!(fields["issuetype"]["subtask"], true);
}

#[test]
fn test_create_story_under_a_new_epic() {
    let Some(live) = Live::start("create story under epic") else {
        return;
    };
    let epic_summary = live.summary("epic");
    let (epic, reply) = live.create(json!({"summary": epic_summary, "type": "epic"}));
    assert!(
        reply.starts_with(&format!("Created {epic} (Epic): ")),
        "{reply}"
    );
    let (story, reply) =
        live.create(json!({"summary": live.summary("story"), "type": "Story", "parent": epic}));
    assert!(
        reply.starts_with(&format!("Created {story} (Story) under {epic}: ")),
        "{reply}"
    );
    let fields = live.issue(&story, "parent,issuetype")["fields"].clone();
    assert_eq!(fields["parent"]["key"], epic.as_str());
    assert_eq!(fields["issuetype"]["name"], "Story");
    let view = ok(live.call("jira_view", json!({"key": story, "comments": 0})));
    assert!(
        view.contains(&format!("\nParent: {epic} {epic_summary}\n")),
        "{view}"
    );
}

#[test]
fn test_view_edit_and_comment() {
    let Some(live) = Live::start("view edit comment") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("before edit")}));
    let view = ok(live.call("jira_view", json!({"key": key})));
    assert!(view.contains("\nDescription:\n(none)\n"), "{view}");
    assert!(view.ends_with("Comments: none"), "{view}");

    let summary = live.summary("after edit");
    let reply = ok(live.call(
        "jira_edit",
        json!({"key": key, "summary": summary, "description": "Edited *body*.", "labels": ["sovran-live"]}),
    ));
    assert!(reply.starts_with(&format!("Updated {key}: ")), "{reply}");
    for field in ["summary", "description", "labels"] {
        assert!(reply.contains(field), "{reply}");
    }
    let fields = live.issue(&key, "summary,description,labels")["fields"].clone();
    assert_eq!(fields["summary"], summary.as_str());
    assert_eq!(fields["labels"], json!(["sovran-live"]));
    assert_eq!(adf_to_markdown(&fields["description"]), "Edited *body*.");

    let reply = ok(live.call(
        "jira_comment",
        json!({"key": key, "body": "A *comment* here."}),
    ));
    assert!(
        reply.starts_with(&format!("Commented on {key} (comment ")),
        "{reply}"
    );
    let comments = live.get(&Request::get(format!("/rest/api/3/issue/{key}/comment")));
    assert_eq!(comments["total"], 1);
    assert_eq!(
        adf_to_markdown(&comments["comments"][0]["body"]),
        "A *comment* here."
    );

    let view = ok(live.call("jira_view", json!({"key": key})));
    assert!(
        view.starts_with(&format!("{key}: {summary}\nType: Task | ")),
        "{view}"
    );
    assert!(view.contains("\nLabels: sovran-live\n"), "{view}");
    assert!(view.contains("\nDescription:\nEdited *body*.\n"), "{view}");
    assert!(view.contains("\nComments (1, oldest first):\n"), "{view}");
    assert!(view.ends_with(":\nA *comment* here."), "{view}");
}
