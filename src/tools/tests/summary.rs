use crate::jira::issues::{Issue, IssueLink, parse};
use crate::tools::summary::*;
use serde_json::json;

#[test]
fn test_issue_line_fills_gaps() {
    let issue: Issue = parse("x", &json!({"key": "ENG-1", "fields": {}})).unwrap();
    assert_eq!(issue_line(&issue), "ENG-1 | - | - | Unassigned | ");
}

#[test]
fn test_when_shortens_jira_timestamps_only() {
    assert_eq!(when("2026-12-01T10:00:00.000+0000"), "2026-12-01 10:00");
    assert_eq!(when("2026-12-01"), "2026-12-01");
    assert_eq!(when("2026-12-01 10:00:00"), "2026-12-01 10:00:00");
    assert_eq!(when(""), "");
}

#[test]
fn test_field_value_shapes() {
    assert_eq!(field_value(&json!(null)), "-");
    assert_eq!(field_value(&json!("text")), "text");
    assert_eq!(field_value(&json!(3.5)), "3.5");
    assert_eq!(field_value(&json!(true)), "true");
    assert_eq!(field_value(&json!([])), "-");
    assert_eq!(field_value(&json!([{"name": "A"}, {"value": "B"}])), "A, B");
    assert_eq!(
        field_value(&json!({"displayName": "Ada", "name": "x"})),
        "Ada"
    );
    assert_eq!(field_value(&json!({"key": "ENG-1"})), "ENG-1");
    assert_eq!(field_value(&json!({"other": 1})), "{\"other\":1}");
    let doc = json!({"type": "doc", "version": 1, "content": [
        {"type": "paragraph", "content": [{"type": "text", "text": "one"}]},
        {"type": "paragraph", "content": [{"type": "text", "text": "two"}]}
    ]});
    assert_eq!(field_value(&doc), "one two");
}

#[test]
fn test_link_line_and_sentence() {
    let entry: IssueLink = parse(
        "x",
        &json!({"type": {"name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
                "inwardIssue": {"key": "ENG-3", "fields": {"summary": "Other"}}}),
    )
    .unwrap();
    assert_eq!(link_line(&entry).unwrap(), "is blocked by ENG-3 Other");
    assert_eq!(link_line(&IssueLink::default()), None);
    assert_eq!(
        link_sentence(
            "ENG-1",
            &entry.link_type,
            crate::jira::resolve::Direction::Outward,
            "ENG-2"
        ),
        "ENG-1 blocks ENG-2"
    );
}

#[test]
fn test_browse_url_and_raw() {
    assert_eq!(
        browse_url("https://acme.atlassian.net/", "ENG-1"),
        "https://acme.atlassian.net/browse/ENG-1"
    );
    assert_eq!(raw(&json!({"a": 1})), "{\n  \"a\": 1\n}");
}

#[test]
fn test_sizes_read_as_people_say_them() {
    use crate::tools::summary::size;
    for (bytes, text) in [
        (0, "0 bytes"),
        (1, "1 byte"),
        (2, "2 bytes"),
        (1023, "1023 bytes"),
        (1024, "1.0 KB"),
        (1536, "1.5 KB"),
        (1024 * 1024 - 1, "1024.0 KB"),
        (1024 * 1024, "1.0 MB"),
        (2_202_010, "2.1 MB"),
        (25 * 1024 * 1024, "25.0 MB"),
        (1024 * 1024 * 1024, "1.0 GB"),
        (5 * 1024 * 1024 * 1024 * 1024, "5120.0 GB"),
    ] {
        assert_eq!(size(bytes), text, "{bytes}");
    }
}
