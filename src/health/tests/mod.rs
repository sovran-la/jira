mod jira_tests;

use super::*;
use crate::config::test_dir::TestDir;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, TransportError};
use serde_json::json;
use std::cell::RefCell;

const SITE: &str = "https://acme.atlassian.net";
const EMAIL: &str = "you@acme.com";
const TOKEN: &str = "tok-SECRET-1234567890";

fn config() -> Config {
    Config {
        site: SITE.into(),
        email: EMAIL.into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into(), "OPS".into()],
        download_dir: None,
    }
}

/// A healthy install on disk.
fn installed(dir: &TestDir) -> Paths {
    let paths = dir.paths();
    config().save(&paths).unwrap();
    secret::write(&paths, TOKEN).unwrap();
    paths
}

struct Checked {
    summary: Summary,
    out: String,
    connects: Vec<(String, Option<Credentials>)>,
}

fn run_check(paths: &Paths, fake: &FakeJira) -> Checked {
    let connects = RefCell::new(Vec::new());
    let connect = |site: &str, credentials: Option<&Credentials>| {
        connects
            .borrow_mut()
            .push((site.to_string(), credentials.cloned()));
        fake.client()
    };
    let mut out = Vec::new();
    let summary = check(&mut out, paths, &connect).unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(!out.contains(TOKEN), "the token was printed:\n{out}");
    Checked {
        summary,
        out,
        connects: connects.into_inner(),
    }
}

fn myself_ok(fake: &FakeJira) {
    fake.on(Method::Get, "/rest/api/3/myself").reply(
        200,
        json!({"accountId": "a", "displayName": "Ada Lovelace", "emailAddress": EMAIL}),
    );
}

fn perms(fake: &FakeJira, key: &str, browse: bool, create: bool) {
    fake.on(Method::Get, "/rest/api/3/mypermissions")
        .query("projectKey", key)
        .reply(
            200,
            json!({"permissions": {
                "BROWSE_PROJECTS": {"havePermission": browse},
                "CREATE_ISSUES": {"havePermission": create},
            }}),
        );
}

fn summary(failures: usize, warnings: usize) -> Summary {
    Summary { failures, warnings }
}

#[test]
fn test_a_healthy_install_passes_every_check() {
    let dir = TestDir::new("health-ok");
    let paths = installed(&dir);
    let fake = FakeJira::new();
    myself_ok(&fake);
    perms(&fake, "ENG", true, true);
    perms(&fake, "OPS", true, true);
    let checked = run_check(&paths, &fake);
    assert_eq!(checked.summary, summary(0, 0));
    verdict(checked.summary).unwrap();

    let lines: Vec<&str> = checked.out.lines().collect();
    assert_eq!(lines.len(), 6, "{}", checked.out);
    assert!(lines[0].starts_with("ok    config: "), "{}", lines[0]);
    assert!(lines[1].starts_with("ok    token: "), "{}", lines[1]);
    #[cfg(unix)]
    assert_eq!(
        lines[1],
        format!("ok    token: {} (mode 0600)", paths.token_file().display())
    );
    assert_eq!(
        lines[2],
        format!("ok    signed in: Ada Lovelace ({EMAIL}) on {SITE}")
    );
    assert_eq!(
        lines[3],
        "ok    project ENG (default): reachable, can create issues"
    );
    assert_eq!(lines[4], "ok    project OPS: reachable, can create issues");
    assert_eq!(lines[5], "All checks passed.");

    assert_eq!(
        checked.connects,
        [(
            SITE.to_string(),
            Some(Credentials {
                email: EMAIL.into(),
                token: TOKEN.into()
            })
        )]
    );
    let requests = fake.requests();
    assert_eq!(requests[0].path, "/rest/api/3/myself");
    assert_eq!(requests[1].query_value("projectKey"), Some("ENG"));
    assert_eq!(
        requests[1].query_value("permissions"),
        Some("BROWSE_PROJECTS,CREATE_ISSUES")
    );
    assert_eq!(requests[2].query_value("projectKey"), Some("OPS"));
    fake.assert_done();
}

/// A failure before Jira is reached: nothing is sent, the rest is skipped.
fn assert_fails_offline(paths: &Paths, failures: usize, expected: &str) {
    let fake = FakeJira::new();
    let checked = run_check(paths, &fake);
    assert_eq!(checked.summary, summary(failures, 0), "{}", checked.out);
    assert!(checked.out.contains(expected), "{}", checked.out);
    assert!(
        checked.out.contains("skip  Jira sign-in and projects"),
        "{}",
        checked.out
    );
    assert!(checked.connects.is_empty());
    assert!(fake.requests().is_empty());
    assert!(verdict(checked.summary).is_err());
}

#[test]
fn test_a_missing_config_fails() {
    let dir = TestDir::new("health-noconfig");
    let paths = installed(&dir);
    std::fs::remove_file(paths.config_file()).unwrap();
    assert_fails_offline(&paths, 1, "FAIL  config: ");
    assert_fails_offline(&paths, 1, "doesn't exist; run `sovran_jira install`");
}

#[test]
fn test_an_unparsable_config_fails() {
    let dir = TestDir::new("health-badconfig");
    let paths = installed(&dir);
    std::fs::write(paths.config_file(), "site = [").unwrap();
    assert_fails_offline(&paths, 1, "is not a valid config");
}

#[test]
fn test_an_invalid_config_fails() {
    let dir = TestDir::new("health-invalid");
    let paths = installed(&dir);
    let text = format!(
        "site = \"{SITE}\"\nemail = \"{EMAIL}\"\ndefault_project = \"SEC\"\nprojects = [\"ENG\"]\n"
    );
    std::fs::write(paths.config_file(), text).unwrap();
    assert_fails_offline(&paths, 1, "is not one of `projects`");
}

#[test]
fn test_a_missing_token_fails() {
    let dir = TestDir::new("health-notoken");
    let paths = installed(&dir);
    secret::delete(&paths).unwrap();
    assert_fails_offline(&paths, 1, "FAIL  token: ");
}

#[cfg(unix)]
#[test]
fn test_a_token_readable_by_others_fails_with_the_chmod_fix() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TestDir::new("health-loose");
    let paths = installed(&dir);
    let loose = std::fs::Permissions::from_mode(0o640);
    std::fs::set_permissions(paths.token_file(), loose).unwrap();
    assert_fails_offline(&paths, 1, "chmod 600");
}

#[cfg(unix)]
#[test]
fn test_the_token_line_shows_the_mode_the_file_has() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TestDir::new("health-mode");
    let paths = installed(&dir);
    for mode in [0o400, 0o600, 0o700] {
        let fake = FakeJira::new();
        myself_ok(&fake);
        perms(&fake, "ENG", true, true);
        perms(&fake, "OPS", true, true);
        std::fs::set_permissions(paths.token_file(), std::fs::Permissions::from_mode(mode))
            .unwrap();
        let checked = run_check(&paths, &fake);
        assert_eq!(checked.summary, summary(0, 0), "{}", checked.out);
        let line = format!(
            "ok    token: {} (mode {mode:04o})\n",
            paths.token_file().display()
        );
        assert!(checked.out.contains(&line), "{line:?} in\n{}", checked.out);
        assert_eq!(checked.out.matches("(mode ").count(), 1, "{}", checked.out);
    }
}

#[test]
fn test_nothing_set_up_fails_both() {
    let dir = TestDir::new("health-empty");
    let paths = dir.paths();
    assert_fails_offline(&paths, 2, "FAIL  config: ");
    let err = verdict(summary(2, 0)).unwrap_err();
    assert_eq!(err.to_string(), "2 health checks failed");
}
