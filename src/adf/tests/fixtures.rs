//! Jira-shaped ADF fixtures (hand-built; see `tests/fixtures/adf/README.md`)
//! render to the expected markdown, and that markdown converts back cleanly.

use serde_json::Value;

use super::assert_round_trip;
use crate::adf::adf_to_markdown;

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
];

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
