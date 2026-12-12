//! Picking the issue type to create, sub-tasks included.

use crate::jira::issues::IssueType;

/// The issue type an issue gets when `type` isn't given and it has no parent.
pub const DEFAULT_ISSUE_TYPE: &str = "Task";

/// Pick the issue type to create in `project`, from `types` (that project's).
///
/// `requested` is matched by name, ignoring case and surrounding space, so
/// `sub-task` finds `Sub-Task`. Without a parent, `requested` defaults to
/// [`DEFAULT_ISSUE_TYPE`] and must not be a sub-task type. With a parent,
/// the issue is a sub-task: `requested` must be a sub-task type, and when it
/// isn't given the project's only sub-task type is used (several is an error
/// asking which).
pub fn issue_type<'a>(
    types: &'a [IssueType],
    requested: Option<&str>,
    has_parent: bool,
    project: &str,
) -> Result<&'a IssueType, String> {
    let names = |subtask: Option<bool>| {
        let names: Vec<&str> = types
            .iter()
            .filter(|t| subtask.is_none_or(|s| t.subtask == s))
            .map(|t| t.name.as_str())
            .collect();
        if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        }
    };
    let requested = match requested.map(str::trim) {
        Some(name) => name,
        None if has_parent => {
            let subtasks: Vec<&IssueType> = types.iter().filter(|t| t.subtask).collect();
            return match subtasks.as_slice() {
                [only] => Ok(only),
                [] => Err(format!(
                    "{project} has no sub-task issue type, so an issue there can't have a \
                     parent. Issue types in {project}: {}",
                    names(None)
                )),
                _ => Err(format!(
                    "{project} has more than one sub-task issue type; pass `type` as one \
                     of: {}",
                    names(Some(true))
                )),
            };
        }
        None => DEFAULT_ISSUE_TYPE,
    };
    let Some(found) = types
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(requested))
    else {
        return Err(format!(
            "{project} has no issue type named {requested:?}. Issue types in {project}: {}",
            names(None)
        ));
    };
    match (has_parent, found.subtask) {
        (true, false) => Err(format!(
            "{:?} isn't a sub-task type, so it can't have a parent. Sub-task types in \
             {project}: {}",
            found.name,
            names(Some(true))
        )),
        (false, true) => Err(format!(
            "{:?} is a sub-task type, so it needs `parent` (the issue it belongs under)",
            found.name
        )),
        _ => Ok(found),
    }
}
