//! Picking the issue type to create, sub-tasks and other children of a
//! parent included.

use crate::jira::issues::IssueType;

/// The issue type an issue gets when `type` isn't given and it has no parent.
pub const DEFAULT_ISSUE_TYPE: &str = "Task";

/// Pick the issue type to create in `project`, from `types` (that project's).
///
/// `requested` is matched by name, ignoring case and surrounding space, so
/// `sub-task` finds `Sub-Task`. Without a parent, `requested` defaults to
/// [`DEFAULT_ISSUE_TYPE`] and must not be a sub-task type. With a parent and
/// no `requested`, the issue is a sub-task of the project's only sub-task
/// type (none, or several, is an error). With a parent and `requested`, any
/// of the project's types goes: a sub-task type makes a sub-task, and any
/// other type (a Story under an Epic, say) is sent as is, for Jira to accept
/// or reject the pairing.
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
                    "{project} has no sub-task issue type, so `parent` without `type` \
                     can't make a sub-task there; pass `type` for another kind of child \
                     (e.g. a Story under an Epic). Issue types in {project}: {}",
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
    if found.subtask && !has_parent {
        return Err(format!(
            "{:?} is a sub-task type, so it needs `parent` (the issue it belongs under)",
            found.name
        ));
    }
    Ok(found)
}
