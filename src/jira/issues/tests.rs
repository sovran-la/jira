use super::*;
use serde_json::json;

#[test]
fn test_parse_reports_a_shape_mismatch_as_decode_under_the_action() {
    let err = parse::<Issue>("reading ENG-1", &json!({"fields": {}})).unwrap_err();
    assert_eq!(err.action, "reading ENG-1");
    assert!(
        matches!(err.kind, ErrorKind::Decode(ref m) if m.contains("key")),
        "{err:?}"
    );
}

#[test]
fn test_issue_reads_with_only_some_fields_present() {
    let issue: Issue = parse(
        "x",
        &json!({"key": "ENG-1", "fields": {"summary": "Hi", "assignee": null, "extra": 1}}),
    )
    .unwrap();
    assert_eq!(issue.key, "ENG-1");
    assert_eq!(issue.fields.summary.as_deref(), Some("Hi"));
    assert!(issue.fields.assignee.is_none());
    assert!(issue.fields.labels.is_empty());

    let bare: Issue = parse("x", &json!({"key": "ENG-2"})).unwrap();
    assert_eq!(bare.fields, IssueFields::default());
}

#[test]
fn test_search_page_has_more() {
    let page = |v| parse::<SearchPage>("x", &v).unwrap().has_more();
    assert!(page(json!({"issues": [], "isLast": false})));
    assert!(!page(
        json!({"issues": [], "isLast": true, "nextPageToken": "t"})
    ));
    assert!(page(json!({"issues": [], "nextPageToken": "t"})));
    assert!(!page(json!({"issues": []})));
}

#[test]
fn test_issue_types_read_issue_types_or_values() {
    for key in ["issueTypes", "values"] {
        let types: IssueTypes = parse(
            "x",
            &json!({key: [{"id": "1", "name": "Sub-task", "subtask": true}, {"id": "2"}]}),
        )
        .unwrap();
        assert_eq!(types.issue_types.len(), 2, "{key}");
        assert!(types.issue_types[0].subtask);
        assert!(!types.issue_types[1].subtask);
    }
}

#[test]
fn test_link_entry_and_transition_target() {
    let link: IssueLink = parse(
        "x",
        &json!({"id": "9", "type": {"name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
                "outwardIssue": {"key": "ENG-2", "fields": {"summary": "Other"}}}),
    )
    .unwrap();
    assert_eq!(link.link_type.outward, "blocks");
    assert_eq!(link.outward_issue.unwrap().summary(), Some("Other"));

    let t: Transition = parse("x", &json!({"id": "1", "name": "Go"})).unwrap();
    assert_eq!(t.target(), "");
}

#[test]
fn test_an_issue_is_named_by_its_key_in_any_case_or_its_id() {
    let issue: Issue = parse("x", &json!({"id": "10042", "key": "ENG-7"})).unwrap();
    let other: IssueRef = parse("x", &json!({"id": "10042", "key": "ENG-7"})).unwrap();
    for wanted in ["ENG-7", "eng-7", " ENG-7 ", "10042"] {
        assert!(issue.is(wanted), "{wanted}");
        assert!(other.is(wanted), "{wanted}");
    }
    for not in ["ENG-70", "ENG-1", "1004", "100420", "", "ENG"] {
        assert!(!issue.is(not), "{not}");
        assert!(!other.is(not), "{not}");
    }
    // No ID read back: only the key names it.
    let bare: IssueRef = parse("x", &json!({"key": "ENG-7"})).unwrap();
    assert!(bare.is("ENG-7"));
    assert!(!bare.is("10042"));
}
