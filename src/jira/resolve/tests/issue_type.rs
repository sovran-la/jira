use super::super::*;
use crate::jira::issues::IssueType;

fn types() -> Vec<IssueType> {
    [
        ("1", "Task", false),
        ("2", "Bug", false),
        ("3", "Sub-Task", true),
    ]
    .into_iter()
    .map(|(id, name, subtask)| IssueType {
        id: id.into(),
        name: name.into(),
        subtask,
    })
    .collect()
}

#[test]
fn test_issue_type_defaults_to_task() {
    assert_eq!(issue_type(&types(), None, false, "ENG").unwrap().id, "1");
}

#[test]
fn test_issue_type_matches_ignoring_case_and_space() {
    let types = types();
    assert_eq!(
        issue_type(&types, Some(" bug "), false, "ENG").unwrap().id,
        "2"
    );
    assert_eq!(
        issue_type(&types, Some("Sub-task"), true, "ENG")
            .unwrap()
            .id,
        "3"
    );
    assert_eq!(
        issue_type(&types, Some("SUB-TASK"), true, "ENG")
            .unwrap()
            .id,
        "3"
    );
}

#[test]
fn test_issue_type_no_match_lists_the_types() {
    let err = issue_type(&types(), Some("Story"), false, "ENG").unwrap_err();
    assert_eq!(
        err,
        "ENG has no issue type named \"Story\". Issue types in ENG: Task, Bug, Sub-Task"
    );
}

#[test]
fn test_with_a_parent_the_default_is_the_subtask_type() {
    assert_eq!(issue_type(&types(), None, true, "ENG").unwrap().id, "3");
}

#[test]
fn test_with_a_parent_a_non_subtask_type_is_refused() {
    let err = issue_type(&types(), Some("Bug"), true, "ENG").unwrap_err();
    assert!(err.contains("\"Bug\" isn't a sub-task type"), "{err}");
    assert!(err.contains("Sub-task types in ENG: Sub-Task"), "{err}");
}

#[test]
fn test_without_a_parent_a_subtask_type_is_refused() {
    let err = issue_type(&types(), Some("sub-task"), false, "ENG").unwrap_err();
    assert!(err.contains("needs `parent`"), "{err}");
}

#[test]
fn test_with_a_parent_no_or_several_subtask_types_are_errors() {
    let plain: Vec<IssueType> = types().into_iter().filter(|t| !t.subtask).collect();
    let err = issue_type(&plain, None, true, "OPS").unwrap_err();
    assert!(err.contains("OPS has no sub-task issue type"), "{err}");

    let mut two = types();
    two.push(IssueType {
        id: "4".into(),
        name: "Chore".into(),
        subtask: true,
    });
    let err = issue_type(&two, None, true, "ENG").unwrap_err();
    assert!(err.contains("more than one sub-task issue type"), "{err}");
    assert!(err.contains("Sub-Task, Chore"), "{err}");
}

#[test]
fn test_issue_type_with_no_types_says_none() {
    let err = issue_type(&[], None, false, "ENG").unwrap_err();
    assert!(err.ends_with("Issue types in ENG: none"), "{err}");
}
