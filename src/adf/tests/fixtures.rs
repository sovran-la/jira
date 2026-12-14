//! ADF fixtures (hand-built, and `live_*` captured from a real site; see
//! `tests/fixtures/adf/README.md`) render to the expected markdown, and that
//! markdown converts back cleanly. The captured ones also pin what Jira does
//! with the ADF we send.

use serde_json::Value;

use super::{SITE, assert_round_trip, projects};
use crate::adf::{adf_to_markdown, markdown_to_adf};

const FIXTURES: &[(&str, &str, &str)] = &[
    (
        "bug_report",
        include_str!("../../../tests/fixtures/adf/bug_report.json"),
        include_str!("../../../tests/fixtures/adf/bug_report.md"),
    ),
    (
        "release_notes",
        include_str!("../../../tests/fixtures/adf/release_notes.json"),
        include_str!("../../../tests/fixtures/adf/release_notes.md"),
    ),
    (
        "comment",
        include_str!("../../../tests/fixtures/adf/comment.json"),
        include_str!("../../../tests/fixtures/adf/comment.md"),
    ),
    (
        "live_description",
        include_str!("../../../tests/fixtures/adf/live_description.json"),
        include_str!("../../../tests/fixtures/adf/live_description.md"),
    ),
    (
        "live_comment",
        include_str!("../../../tests/fixtures/adf/live_comment.json"),
        include_str!("../../../tests/fixtures/adf/live_comment.md"),
    ),
];

/// The captured fixtures: (name, the markdown the live suite sent, what
/// Jira stored and returned on GET).
const CAPTURED: &[(&str, &str, &str)] = &[
    (
        "live_description",
        include_str!("../../../tests/fixtures/adf/live_description.source.md"),
        include_str!("../../../tests/fixtures/adf/live_description.json"),
    ),
    (
        "live_comment",
        include_str!("../../../tests/fixtures/adf/live_comment.source.md"),
        include_str!("../../../tests/fixtures/adf/live_comment.json"),
    ),
];

/// `value` with the one thing Jira was seen to add taken out again: an empty
/// `attrs` on `tableHeader` and `tableCell`.
fn without_jiras_cell_attrs(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(without_jiras_cell_attrs).collect()),
        Value::Object(map) => {
            let cell = matches!(
                map.get("type").and_then(Value::as_str),
                Some("tableHeader" | "tableCell")
            );
            Value::Object(
                map.iter()
                    .filter(|(k, v)| {
                        !(cell
                            && k.as_str() == "attrs"
                            && v.as_object().is_some_and(|a| a.is_empty()))
                    })
                    .map(|(k, v)| (k.clone(), without_jiras_cell_attrs(v)))
                    .collect(),
            )
        }
        other => other.clone(),
    }
}

/// Jira Cloud stored exactly the ADF we sent, apart from an empty `attrs`
/// on table cells. If the converter's output drifts from what Jira holds,
/// this fails offline; the live suite recaptures the other side.
#[test]
fn test_captured_fixtures_are_what_we_send_plus_empty_cell_attrs() {
    for (name, source, json) in CAPTURED {
        let stored: Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("{name}: {e}"));
        let sent = markdown_to_adf(source, SITE, &projects());
        assert_eq!(without_jiras_cell_attrs(&stored), sent, "fixture {name}");
    }
}

#[test]
fn test_jira_added_empty_attrs_to_every_captured_table_cell() {
    let stored: Value = serde_json::from_str(CAPTURED[0].2).unwrap();
    let rows = stored["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|node| node["type"] == "table")
        .flat_map(|table| table["content"].as_array().unwrap().iter());
    let cells: Vec<&Value> = rows
        .flat_map(|row| row["content"].as_array().unwrap().iter())
        .collect();
    assert_eq!(cells.len(), 9);
    for cell in cells {
        assert_eq!(cell["attrs"], serde_json::json!({}), "{cell}");
    }
}

#[test]
fn test_without_jiras_cell_attrs_keeps_everything_else() {
    let value = serde_json::json!([
        {"type": "tableCell", "attrs": {}, "content": []},
        {"type": "tableCell", "attrs": {"colwidth": [100]}},
        {"type": "paragraph", "attrs": {}},
    ]);
    assert_eq!(
        without_jiras_cell_attrs(&value),
        serde_json::json!([
            {"type": "tableCell", "content": []},
            {"type": "tableCell", "attrs": {"colwidth": [100]}},
            {"type": "paragraph", "attrs": {}},
        ])
    );
}

/// A list item whose first child is a list (`- - x`) was accepted by Jira
/// and stored as sent (docs/todo/adf-list-item-first-child.md, settled live).
#[test]
fn test_jira_kept_a_list_item_that_starts_with_a_list() {
    let stored: Value = serde_json::from_str(CAPTURED[1].2).unwrap();
    let item = &stored["content"][1]["content"][0];
    assert_eq!(item["type"], "listItem");
    assert_eq!(item["content"][0]["type"], "bulletList");
    let ordered_item = &stored["content"][2]["content"][0];
    assert_eq!(stored["content"][2]["type"], "orderedList");
    assert_eq!(ordered_item["content"][0]["type"], "bulletList");
}

#[test]
fn test_fixtures_render_to_expected_markdown() {
    for (name, json, expected) in FIXTURES {
        let doc: Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("{name}: {e}"));
        let markdown = adf_to_markdown(&doc);
        assert_eq!(markdown, expected.trim_end_matches('\n'), "fixture {name}");
    }
}

#[test]
fn test_fixture_markdown_converts_back_stably() {
    for (_, json, _) in FIXTURES {
        let doc: Value = serde_json::from_str(json).unwrap();
        assert_round_trip(&adf_to_markdown(&doc));
    }
}
