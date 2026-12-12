//! Step 4 after the lookup: permissions, the default, reruns, and end of
//! input. The lookup itself is in `projects_lookup_tests`.

use super::*;
use crate::jira::types::Project;
use crate::setup::projects::{self, Chosen, entries as project_entries, label as project_label};

pub(super) fn ask(fake: &FakeJira, lines: &str) -> (Result<Chosen, Stop>, String) {
    ask_with(fake, lines, &[], None)
}

fn ask_with(
    fake: &FakeJira,
    lines: &str,
    keys: &[&str],
    default: Option<&str>,
) -> (Result<Chosen, Stop>, String) {
    let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
    let client = fake.client();
    with_prompt(lines, &[], |p| projects::ask(p, &client, &keys, default))
}

pub(super) fn keys(chosen: &Chosen) -> Vec<&str> {
    chosen.projects.iter().map(|p| p.key.as_str()).collect()
}

/// The value of `name` on each project search that carries it, in order:
/// `"query"` for the name searches, `"keys"` for the exact-key lookups.
pub(super) fn searched_by(fake: &FakeJira, name: &str) -> Vec<String> {
    fake.requests()
        .iter()
        .filter(|r| r.path == "/rest/api/3/project/search")
        .filter_map(|r| r.query_value(name).map(str::to_string))
        .collect()
}

#[test]
fn test_entries_split_trim_and_drop_repeats() {
    assert_eq!(project_entries(" ENG , ops,,eng, Ops ,  "), ["ENG", "ops"]);
    assert!(project_entries(" , ,").is_empty());
}

#[test]
fn test_label_is_key_dash_name() {
    let project = Project {
        id: "1".into(),
        key: "ENG".into(),
        name: "Engineering".into(),
    };
    assert_eq!(project_label(&project), "ENG - Engineering");
}

#[test]
fn test_browse_but_not_create_is_kept_with_a_warning() {
    let fake = FakeJira::new();
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, false);
    let (result, out) = ask(&fake, "ENG\n");
    assert_eq!(keys(&result.unwrap()), ["ENG"]);
    assert!(
        out.contains("Warning: this account can browse ENG - Engineering but can't create issues"),
        "{out}"
    );
}

#[test]
fn test_cant_browse_is_dropped_with_a_warning() {
    let fake = FakeJira::new();
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, true);
    key(&fake, "SEC", "Security");
    perms(&fake, "SEC", false, false);
    let (result, out) = ask(&fake, "ENG, SEC\n");
    let chosen = result.unwrap();
    assert_eq!(keys(&chosen), ["ENG"]);
    assert_eq!(
        chosen.default, "ENG",
        "one project left needs no default pick"
    );
    assert!(
        out.contains("Warning: this account can't browse SEC - Security, so it was left out."),
        "{out}"
    );
    assert!(!out.contains("Which project is the default"), "{out}");
}

#[test]
fn test_zero_projects_asks_again() {
    let fake = FakeJira::new();
    search(&fake, "Nope", &[]);
    key(&fake, "SEC", "Security");
    perms(&fake, "SEC", false, false);
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, true);
    // Skip the only entry; then one that can't be browsed; then a blank
    // line (asks again, no current value); then one that works.
    let (result, out) = ask(&fake, "Nope\n\nSEC\n\nENG\n");
    assert_eq!(keys(&result.unwrap()), ["ENG"]);
    assert_eq!(
        out.matches("At least one project is required.").count(),
        2,
        "{out}"
    );
    fake.assert_done();
}

#[test]
fn test_with_several_projects_the_default_is_asked() {
    let fake = FakeJira::new();
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, true);
    key(&fake, "OPS", "Operations");
    perms(&fake, "OPS", true, true);
    let (result, out) = ask(&fake, "ENG, OPS\n3\n2\n");
    let chosen = result.unwrap();
    assert_eq!(keys(&chosen), ["ENG", "OPS"]);
    assert_eq!(chosen.default, "OPS");
    assert!(
        out.contains("  1. ENG - Engineering\n  2. OPS - Operations\nDefault project [1-2]: "),
        "{out}"
    );
}

#[test]
fn test_rerun_keeps_the_list_rechecks_it_and_preselects_the_default() {
    let fake = FakeJira::new();
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, true);
    key(&fake, "OPS", "Operations");
    perms(&fake, "OPS", true, true);
    let (result, out) = ask_with(&fake, "\n\n", &["ENG", "OPS"], Some("OPS"));
    let chosen = result.unwrap();
    assert_eq!(keys(&chosen), ["ENG", "OPS"]);
    assert_eq!(chosen.default, "OPS");
    assert!(out.contains("[ENG, OPS]: "), "{out}");
    assert!(out.contains("Default project [2]: "), "{out}");
    fake.assert_done();
}

#[test]
fn test_rerun_with_the_old_default_gone_asks_without_a_preselect() {
    let fake = FakeJira::new();
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, true);
    key(&fake, "OPS", "Operations");
    perms(&fake, "OPS", true, true);
    let (result, out) = ask_with(&fake, "ENG, OPS\n1\n", &["SEC"], Some("SEC"));
    assert_eq!(result.unwrap().default, "ENG");
    assert!(out.contains("Default project [1-2]: "), "{out}");
}

#[test]
fn test_a_failed_permission_check_stops() {
    let fake = FakeJira::new();
    key(&fake, "ENG", "Engineering");
    fake.on(Method::Get, "/rest/api/3/mypermissions")
        .reply(401, json!({}));
    let (result, _) = ask(&fake, "ENG, OPS\n");
    match result {
        Err(Stop::Failed(message)) => assert!(message.contains("permissions"), "{message}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(fake.requests().len(), 2, "nothing after the stop");
}

#[test]
fn test_end_of_input_stops_at_each_project_prompt() {
    let fake = FakeJira::new();
    let (result, _) = ask(&fake, "");
    assert!(is_eof(&result.unwrap_err()));

    search(&fake, "Nope", &[]);
    let (result, _) = ask(&fake, "Nope\n");
    assert!(is_eof(&result.unwrap_err()), "at the retype");

    search(&fake, "P", &[("PA", "A"), ("PB", "B")]);
    let (result, _) = ask(&fake, "P\n");
    assert!(is_eof(&result.unwrap_err()), "at the pick");

    for name in ["ENG", "OPS"] {
        key(&fake, name, name);
        perms(&fake, name, true, true);
    }
    let (result, _) = ask(&fake, "ENG, OPS\n");
    assert!(is_eof(&result.unwrap_err()), "at the default");
    fake.assert_done();
}
