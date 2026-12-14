//! `jira_transition` against the real site: the listing matches Jira's own
//! transitions, a move by transition name or by status name (any case)
//! lands in that status, and an unknown name lists the options instead.

use crate::support::{Live, ok, text};
use serde_json::{Value, json};
use sovran_jira::jira::Request;

/// (transition name, target status) as Jira lists them for `key`.
fn transitions(live: &Live, key: &str) -> Vec<(String, String)> {
    let value = live.get(&Request::get(format!(
        "/rest/api/3/issue/{key}/transitions"
    )));
    let list = value["transitions"].as_array().cloned().unwrap_or_default();
    let name = |value: &Value| value.as_str().unwrap_or_default().to_string();
    list.iter()
        .map(|t| (name(&t["name"]), name(&t["to"]["name"])))
        .collect()
}

fn status(live: &Live, key: &str) -> String {
    let issue = live.issue(key, "status");
    issue["fields"]["status"]["name"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[test]
fn test_list_then_move_by_transition_name_and_by_status_name() {
    let Some(live) = Live::start("transition") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("moves")}));
    let start = status(&live, &key);
    let available = transitions(&live, &key);
    assert!(available.len() >= 2, "{available:?}");

    let listing = ok(live.call("jira_transition", json!({"key": key})));
    let mut expected = format!("Transitions available for {key}:");
    for (name, to) in &available {
        expected.push_str(&format!("\n- {name} -> {to}"));
    }
    assert_eq!(listing, expected);

    // By transition name, to a status other than the starting one.
    let (name, target) = available
        .iter()
        .find(|(_, to)| *to != start)
        .cloned()
        .unwrap_or_else(|| panic!("no transition leaves {start}: {available:?}"));
    let reply = ok(live.call("jira_transition", json!({"key": key, "to": name})));
    assert_eq!(
        reply,
        format!("{key} moved to {target} (transition {name:?}).")
    );
    assert_eq!(status(&live, &key), target);

    // Back by the status name, in another case.
    let back = transitions(&live, &key)
        .into_iter()
        .find(|(_, to)| *to == start)
        .unwrap_or_else(|| panic!("no transition back to {start}"));
    let reply = ok(live.call(
        "jira_transition",
        json!({"key": key, "to": start.to_uppercase()}),
    ));
    assert_eq!(
        reply,
        format!("{key} moved to {start} (transition {:?}).", back.0)
    );
    assert_eq!(status(&live, &key), start);
}

#[test]
fn test_an_unknown_target_lists_the_options_and_changes_nothing() {
    let Some(live) = Live::start("transition unknown") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("stays put")}));
    let start = status(&live, &key);
    let result = live.call(
        "jira_transition",
        json!({"key": key, "to": "no such status zz"}),
    );
    let reply = text(&result);
    assert!(result.is_error, "{reply}");
    assert!(
        reply.starts_with(&format!(
            "No transition or status matches \"no such status zz\". Transitions available for {key}:"
        )),
        "{reply}"
    );
    assert_eq!(status(&live, &key), start);
}
