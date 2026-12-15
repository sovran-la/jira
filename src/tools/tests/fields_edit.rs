//! `jira_edit`'s priority, due date, components, fix versions and
//! `assignee: none`, resolved through the issue's editmeta.

use super::{SITE, call, err, ok, ready};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response};
use serde_json::{Value, json};

const PATH: &str = "/rest/api/3/issue/ENG-1";
const EDITMETA: &str = "/rest/api/3/issue/ENG-1/editmeta";

/// ENG-1's editmeta: priorities, two components, versions, a due date.
pub(super) fn editmeta() -> Value {
    json!({"fields": {
        "priority": {"allowedValues": [
            {"id": "1", "name": "Highest"}, {"id": "2", "name": "High"}, {"id": "5", "name": "Lowest"}
        ]},
        "duedate": {"name": "Due date"},
        "components": {"allowedValues": [{"id": "10", "name": "UI"}, {"id": "11", "name": "API"}]},
        "fixVersions": {"allowedValues": [{"id": "20", "name": "1.0"}, {"id": "21", "name": "2.0"}]}
    }})
}

fn edit(args: Value, meta: Value) -> (FakeJira, Result<String, String>) {
    let fake = FakeJira::new();
    fake.on(Method::Get, EDITMETA).reply(200, meta);
    fake.on(Method::Put, PATH).respond(Response::new(204, ""));
    let mut args = args;
    args["key"] = json!("ENG-1");
    let result = call("jira_edit", args, &ready(&fake));
    let text = super::text(&result);
    (fake, if result.is_error { Err(text) } else { Ok(text) })
}

fn sent(fake: &FakeJira) -> Vec<Request> {
    fake.requests()
}

fn put(fields: Value) -> Request {
    Request::put(PATH, json!({"fields": fields}))
}

#[test]
fn test_each_new_field_is_resolved_and_sent_alone() {
    for (args, fields, said) in [
        (
            json!({"priority": "high"}),
            json!({"priority": {"id": "2"}}),
            "priority (High)",
        ),
        (
            json!({"priority": "LOWEST"}),
            json!({"priority": {"id": "5"}}),
            "priority (Lowest)",
        ),
        (
            json!({"due_date": "2027-01-15"}),
            json!({"duedate": "2027-01-15"}),
            "due date (2027-01-15)",
        ),
        (
            json!({"due_date": "none"}),
            json!({"duedate": null}),
            "due date (cleared)",
        ),
        (
            json!({"due_date": " NONE "}),
            json!({"duedate": null}),
            "due date (cleared)",
        ),
        (
            json!({"components": ["api", "UI"]}),
            json!({"components": [{"id": "11"}, {"id": "10"}]}),
            "components (API, UI)",
        ),
        (
            json!({"components": []}),
            json!({"components": []}),
            "components (cleared)",
        ),
        (
            json!({"fix_versions": ["2.0"]}),
            json!({"fixVersions": [{"id": "21"}]}),
            "fix versions (2.0)",
        ),
        (
            json!({"fix_versions": []}),
            json!({"fixVersions": []}),
            "fix versions (cleared)",
        ),
    ] {
        let (fake, reply) = edit(args.clone(), editmeta());
        let reply = reply.unwrap_or_else(|e| panic!("{args}: {e}"));
        assert_eq!(sent(&fake), [Request::get(EDITMETA), put(fields)], "{args}");
        assert_eq!(
            reply,
            format!("Updated ENG-1: {said}.\n{SITE}/browse/ENG-1"),
            "{args}"
        );
    }
}

#[test]
fn test_everything_at_once_reads_back_in_one_put() {
    let fake = FakeJira::new();
    fake.on(Method::Get, EDITMETA).reply(200, editmeta());
    fake.on(Method::Put, PATH).respond(Response::new(204, ""));
    let reply = ok(call(
        "jira_edit",
        json!({"key": "ENG-1", "summary": "S", "assignee": "none", "priority": "Highest",
               "due_date": "2028-02-29", "components": ["UI"], "fix_versions": ["1.0", "2.0"]}),
        &ready(&fake),
    ));
    assert_eq!(
        sent(&fake),
        [
            Request::get(EDITMETA),
            put(json!({
                "summary": "S",
                "assignee": null,
                "priority": {"id": "1"},
                "duedate": "2028-02-29",
                "components": [{"id": "10"}],
                "fixVersions": [{"id": "20"}, {"id": "21"}],
            })),
        ]
    );
    assert_eq!(
        reply,
        format!(
            "Updated ENG-1: assignee (unassigned), components (UI), due date (2028-02-29), \
             fix versions (1.0, 2.0), priority (Highest), summary.\n{SITE}/browse/ENG-1"
        )
    );
}

#[test]
fn test_assignee_none_unassigns_without_a_lookup_or_editmeta() {
    for none in ["none", "None", " NONE "] {
        let fake = FakeJira::new();
        fake.on(Method::Put, PATH).respond(Response::new(204, ""));
        let reply = ok(call(
            "jira_edit",
            json!({"key": "ENG-1", "assignee": none}),
            &ready(&fake),
        ));
        assert_eq!(sent(&fake), [put(json!({"assignee": null}))]);
        assert_eq!(
            reply,
            format!("Updated ENG-1: assignee (unassigned).\n{SITE}/browse/ENG-1")
        );
    }
}

#[test]
fn test_a_0_1_edit_fetches_no_editmeta() {
    let fake = FakeJira::new();
    fake.on(Method::Put, PATH).respond(Response::new(204, ""));
    ok(call(
        "jira_edit",
        json!({"key": "ENG-1", "labels": ["a"]}),
        &ready(&fake),
    ));
    assert_eq!(sent(&fake), [put(json!({"labels": ["a"]}))]);
}

#[test]
fn test_an_unknown_name_lists_the_allowed_values_and_changes_nothing() {
    for (args, expected) in [
        (
            json!({"priority": "Urgent"}),
            "no priority is named \"Urgent\" for ENG-1. The values allowed are:\n- Highest\n- High\n- Lowest",
        ),
        (
            json!({"components": ["UI", "Backend"]}),
            "no component is named \"Backend\" for ENG-1. The values allowed are:\n- UI\n- API",
        ),
        (
            json!({"fix_versions": ["3.0"]}),
            "no fix version is named \"3.0\" for ENG-1. The values allowed are:\n- 1.0\n- 2.0",
        ),
        (
            json!({"components": [" "]}),
            "no component is named \"\" for ENG-1. The values allowed are:\n- UI\n- API",
        ),
    ] {
        let fake = FakeJira::new();
        fake.on(Method::Get, EDITMETA).reply(200, editmeta());
        let mut call_args = args.clone();
        call_args["key"] = json!("ENG-1");
        let message = err(call("jira_edit", call_args, &ready(&fake)));
        assert_eq!(message, expected, "{args}");
        assert_eq!(sent(&fake), [Request::get(EDITMETA)], "{args}: no PUT");
    }
}

#[test]
fn test_several_matching_names_is_an_error() {
    let meta = json!({"fields": {"fixVersions": {"allowedValues": [
        {"id": "20", "name": "Beta"}, {"id": "21", "name": "BETA"}
    ]}}});
    let (fake, reply) = edit(json!({"fix_versions": ["beta"]}), meta);
    let message = reply.unwrap_err();
    assert!(
        message.starts_with("\"beta\" matches more than one fix version for ENG-1"),
        "{message}"
    );
    assert!(
        message.ends_with("- Beta (ID 20)\n- BETA (ID 21)"),
        "{message}"
    );
    assert_eq!(sent(&fake), [Request::get(EDITMETA)]);
}

#[test]
fn test_a_field_the_project_does_not_use_says_so() {
    for (args, field) in [
        (json!({"priority": "High"}), "priority"),
        (json!({"due_date": "2027-01-15"}), "due date"),
        (json!({"due_date": "none"}), "due date"),
        (json!({"components": ["UI"]}), "components"),
        (json!({"components": []}), "components"),
        (json!({"fix_versions": []}), "fix versions"),
    ] {
        let (fake, reply) = edit(args.clone(), json!({"fields": {"summary": {}}}));
        assert_eq!(
            reply.unwrap_err(),
            format!(
                "ENG-1 has no {field} field: Jira doesn't list one for it, so its project \
                 doesn't use {field}"
            ),
            "{args}"
        );
        assert_eq!(sent(&fake), [Request::get(EDITMETA)], "{args}");
    }
}

#[test]
fn test_a_bad_due_date_is_refused_before_any_request() {
    for bad in [
        "2027-02-30",
        "next friday",
        "2027-1-5",
        "2027/01/05",
        "27-01-05",
        "2027-13-01",
        "2027-00-10",
        "2027-01-00",
        "2027-01-32",
        "2100-02-29",
        "2027-01-15T00:00",
    ] {
        let fake = FakeJira::new();
        let message = err(call(
            "jira_edit",
            json!({"key": "ENG-1", "due_date": bad}),
            &ready(&fake),
        ));
        assert!(
            message.starts_with("`due_date` must be a date written YYYY-MM-DD"),
            "{bad}: {message}"
        );
        assert!(message.contains(", or `none` to clear it"), "{message}");
        assert!(message.contains(&format!("{bad:?}")), "{message}");
        assert_eq!(fake.requests(), [], "{bad}");
    }
}

#[test]
fn test_editmeta_failing_is_reported_and_nothing_is_put() {
    let fake = FakeJira::new();
    fake.on(Method::Get, EDITMETA)
        .reply(403, json!({"errorMessages": ["No"]}));
    let message = err(call(
        "jira_edit",
        json!({"key": "ENG-1", "priority": "High"}),
        &ready(&fake),
    ));
    assert!(
        message.starts_with("reading which fields ENG-1 can take: "),
        "{message}"
    );
    assert_eq!(sent(&fake), [Request::get(EDITMETA)]);
}

#[test]
fn test_nothing_to_change_names_the_new_arguments_too() {
    let fake = FakeJira::new();
    let message = err(call(
        "jira_edit",
        json!({"key": "ENG-1", "priority": " "}),
        &ready(&fake),
    ));
    assert!(
        message.contains("`priority`, `due_date`, `components` or `fix_versions`"),
        "{message}"
    );
    assert_eq!(fake.requests(), []);
}
