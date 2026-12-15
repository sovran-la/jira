//! Invalid arguments are clear error results that send nothing, and every
//! schema describes every argument.

use super::{call, err, ready, valid_args};
use crate::jira::fake::FakeJira;
use crate::server::AppContext;
use crate::tools::args::{issue_key, project_key};
use crate::tools::{
    AttachTool, AttachmentTool, CommentTool, CreateTool, DeleteTool, EditTool, LinkTool,
    SearchTool, TOOL_NAMES, TransitionTool, ViewTool, WatchTool,
};
use serde_json::{Value, json};
use sml_mcps::Tool;

/// Call with `args`, assert an error result containing `needle` and no
/// request sent.
#[track_caller]
fn refused(name: &str, args: Value, needle: &str) {
    let fake = FakeJira::new();
    let message = err(call(name, args.clone(), &ready(&fake)));
    assert!(message.contains(needle), "{name} {args}: {message}");
    assert!(
        fake.requests().is_empty(),
        "{name} {args}: {:?}",
        fake.requests()
    );
}

#[test]
fn test_unknown_arguments_are_refused_by_name() {
    for name in TOOL_NAMES {
        let mut args = valid_args(name);
        args["frobnicate"] = json!(true);
        refused(
            name,
            args,
            &format!("Invalid arguments for {name}: unknown field `frobnicate`"),
        );
    }
}

#[test]
fn test_missing_required_arguments_are_refused() {
    for (name, missing) in [
        ("jira_search", "jql"),
        ("jira_view", "key"),
        ("jira_create", "summary"),
        ("jira_edit", "key"),
        ("jira_comment", "body"),
        ("jira_link", "relation"),
        ("jira_transition", "key"),
        ("jira_watch", "action"),
        ("jira_attach", "path"),
        ("jira_attachment", "action"),
        ("jira_delete", "key"),
    ] {
        let mut args = valid_args(name);
        args.as_object_mut().unwrap().remove(missing);
        refused(name, args, &format!("missing field `{missing}`"));
    }
    // No arguments at all reads as an empty object.
    refused("jira_view", Value::Null, "missing field `key`");
}

#[test]
fn test_wrong_types_are_refused() {
    refused(
        "jira_search",
        json!({"jql": 3}),
        "invalid type: integer `3`, expected a string",
    );
    refused(
        "jira_search",
        json!({"jql": "x", "limit": "5"}),
        "invalid type",
    );
    refused(
        "jira_search",
        json!({"jql": "x", "limit": -1}),
        "invalid value",
    );
    refused(
        "jira_view",
        json!({"key": "ENG-1", "raw": "yes"}),
        "invalid type",
    );
    refused(
        "jira_create",
        json!({"summary": "x", "labels": "a"}),
        "invalid type",
    );
}

#[test]
fn test_blank_required_text_is_refused() {
    refused(
        "jira_search",
        json!({"jql": "  "}),
        "`jql` must not be empty",
    );
    refused(
        "jira_create",
        json!({"summary": ""}),
        "`summary` must not be empty",
    );
    refused(
        "jira_comment",
        json!({"key": "ENG-1", "body": " "}),
        "`body` must not be empty",
    );
    refused(
        "jira_link",
        json!({"from": "ENG-1", "relation": "", "to": "ENG-2"}),
        "`relation` must not be empty",
    );
}

#[test]
fn test_malformed_keys_are_refused_before_reaching_a_url() {
    for bad in [
        "ENG-1?x",
        "ENG-1/comment",
        "ENG",
        "-1",
        "1ENG-1",
        "ENG-x",
        "ENG 1",
        "ENG-1#",
    ] {
        refused(
            "jira_view",
            json!({"key": bad}),
            "must be an issue key like ENG-123",
        );
    }
    refused(
        "jira_link",
        json!({"from": "ENG-1", "relation": "blocks", "to": "nope"}),
        "`to` must be an issue key",
    );
    refused(
        "jira_create",
        json!({"summary": "x", "parent": "ENG"}),
        "`parent` must be an issue key",
    );
    refused(
        "jira_create",
        json!({"summary": "x", "project": "EN/G"}),
        "`project` must be a project key like ENG",
    );
}

#[test]
fn test_key_shapes() {
    for good in ["ENG-1", " eng-12 ", "A_B2-300", "10001"] {
        assert!(issue_key("key", good).is_ok(), "{good}");
    }
    for good in ["ENG", "eng", "A_1", "10000"] {
        assert!(project_key(good).is_ok(), "{good}");
    }
    for bad in ["", "E-NG", "1ENG", "EN G", "ENG?"] {
        assert!(project_key(bad).is_err(), "{bad}");
    }
}

fn tools() -> Vec<Box<dyn Tool<AppContext>>> {
    vec![
        Box::new(SearchTool),
        Box::new(ViewTool),
        Box::new(CreateTool),
        Box::new(EditTool),
        Box::new(CommentTool),
        Box::new(LinkTool),
        Box::new(TransitionTool),
        Box::new(WatchTool),
        Box::new(AttachTool),
        Box::new(AttachmentTool::default()),
        Box::new(DeleteTool),
    ]
}

#[test]
fn test_every_schema_describes_every_argument_and_allows_no_others() {
    let expected: [(&str, &[&str], &[&str]); 11] = [
        ("jira_search", &["jql", "limit", "fields", "raw"], &["jql"]),
        ("jira_view", &["key", "comments", "raw"], &["key"]),
        (
            "jira_create",
            &[
                "summary",
                "description",
                "type",
                "project",
                "parent",
                "assignee",
                "labels",
                "priority",
                "due_date",
                "components",
                "fix_versions",
                "raw",
            ],
            &["summary"],
        ),
        (
            "jira_edit",
            &[
                "key",
                "summary",
                "description",
                "assignee",
                "labels",
                "priority",
                "due_date",
                "components",
                "fix_versions",
                "raw",
            ],
            &["key"],
        ),
        ("jira_comment", &["key", "body", "raw"], &["key", "body"]),
        (
            "jira_link",
            &["from", "relation", "to", "raw"],
            &["from", "relation", "to"],
        ),
        ("jira_transition", &["key", "to", "raw"], &["key"]),
        (
            "jira_watch",
            &["key", "action", "user", "raw"],
            &["key", "action"],
        ),
        ("jira_attach", &["key", "path", "raw"], &["key", "path"]),
        (
            "jira_attachment",
            &["key", "action", "id", "raw"],
            &["key", "action"],
        ),
        ("jira_delete", &["key", "include_subtasks", "raw"], &["key"]),
    ];
    let tools = tools();
    assert_eq!(tools.len(), expected.len());
    for (tool, (name, properties, required)) in tools.iter().zip(expected) {
        assert_eq!(tool.name(), name);
        assert!(!tool.description().is_empty(), "{name}");
        let schema = tool.schema();
        assert_eq!(schema["type"], "object", "{name}");
        assert_eq!(schema["additionalProperties"], false, "{name}");
        assert_eq!(schema["required"], json!(required), "{name}");
        let props = schema["properties"].as_object().unwrap();
        let mut got: Vec<&str> = props.keys().map(String::as_str).collect();
        let mut want = properties.to_vec();
        got.sort_unstable();
        want.sort_unstable();
        assert_eq!(got, want, "{name}");
        for (prop, spec) in props {
            let description = spec["description"].as_str().unwrap_or("");
            assert!(description.len() > 10, "{name}.{prop} needs a description");
            assert!(spec["type"].is_string(), "{name}.{prop} needs a type");
        }
        assert_eq!(props["raw"]["default"], false, "{name}");
    }
}

#[test]
fn test_limits_are_in_the_schemas() {
    let search = SearchTool.schema();
    assert_eq!(search["properties"]["limit"]["maximum"], 100);
    assert_eq!(search["properties"]["limit"]["default"], 20);
    let view = ViewTool.schema();
    assert_eq!(view["properties"]["comments"]["default"], 5);
    assert_eq!(view["properties"]["comments"]["minimum"], 0);
}
