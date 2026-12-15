//! The 0.2 header lines of `jira_view`: due date, components, fix versions,
//! watcher count and attachments, each only when set.

use super::{call, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use crate::tools::view::VIEW_FIELDS;
use serde_json::{Value, json};

fn view(fields: Value) -> String {
    let fake = FakeJira::new();
    let mut all = json!({"summary": "S"});
    for (name, value) in fields.as_object().unwrap() {
        all[name] = value.clone();
    }
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, json!({"key": "ENG-1", "fields": all}));
    let reply = ok(call(
        "jira_view",
        json!({"key": "ENG-1", "comments": 0}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [Request::get("/rest/api/3/issue/ENG-1").query("fields", VIEW_FIELDS)]
    );
    reply
}

/// The header lines between `Labels:` and `URL:`.
fn middle(reply: &str) -> String {
    let start = reply.find("Labels: ").unwrap();
    let end = reply.find("URL: ").unwrap();
    reply[start..end]
        .lines()
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn test_the_view_asks_for_the_new_fields() {
    for field in [
        "duedate",
        "components",
        "fixVersions",
        "watches",
        "attachment",
    ] {
        assert!(VIEW_FIELDS.split(',').any(|f| f == field), "{field}");
    }
}

#[test]
fn test_every_new_line_when_all_are_set() {
    let reply = view(json!({
        "duedate": "2027-01-15",
        "components": [{"id": "10", "name": "UI"}, {"id": "11", "name": "API"}],
        "fixVersions": [{"id": "20", "name": "1.0"}],
        "watches": {"watchCount": 3, "isWatching": true},
        "issuelinks": [{"type": {"name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
                        "outwardIssue": {"key": "ENG-2"}}],
        "attachment": [
            {"id": "10001", "filename": "report.pdf", "size": 2_202_010, "mimeType": "application/pdf"},
            {"id": 10002, "filename": "notes.txt", "size": 1},
            {"id": "10003", "filename": "big.bin", "size": 3_221_225_472_u64},
            {"id": "10004", "filename": "mystery"}
        ]
    }));
    assert_eq!(
        middle(&reply),
        "Due: 2027-01-15\n\
         Components: UI, API\n\
         Fix versions: 1.0\n\
         Watchers: 3\n\
         Links:\n\
         - blocks ENG-2\n\
         Attachments:\n\
         - report.pdf (2.1 MB, ID 10001)\n\
         - notes.txt (1 byte, ID 10002)\n\
         - big.bin (3.0 GB, ID 10003)\n\
         - mystery (size unknown, ID 10004)"
    );
}

#[test]
fn test_nothing_new_is_shown_when_unset_empty_or_null() {
    for fields in [
        json!({}),
        json!({"duedate": null, "components": [], "fixVersions": [], "watches": {"watchCount": 0},
               "attachment": []}),
        json!({"duedate": "", "components": null, "fixVersions": null, "watches": null,
               "attachment": null}),
    ] {
        let reply = view(fields.clone());
        assert_eq!(middle(&reply), "Links: none", "{fields}");
    }
}

#[test]
fn test_each_line_alone() {
    for (fields, line) in [
        (json!({"duedate": "2028-02-29"}), "Due: 2028-02-29"),
        (json!({"components": [{"name": "UI"}]}), "Components: UI"),
        (
            json!({"fixVersions": [{"name": "2.0"}, {"name": "2.1"}]}),
            "Fix versions: 2.0, 2.1",
        ),
        (json!({"watches": {"watchCount": 1}}), "Watchers: 1"),
    ] {
        assert_eq!(
            middle(&view(fields.clone())),
            format!("{line}\nLinks: none"),
            "{fields}"
        );
    }
    assert_eq!(
        middle(&view(
            json!({"attachment": [{"id": "7", "filename": "a.png", "size": 1536}]})
        )),
        "Links: none\nAttachments:\n- a.png (1.5 KB, ID 7)"
    );
}
