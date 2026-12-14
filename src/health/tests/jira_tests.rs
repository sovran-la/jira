//! The checks that reach Jira: `/myself` and the projects.

use super::*;

#[test]
fn test_a_rejected_token_fails_and_skips_the_projects() {
    let dir = TestDir::new("health-401");
    let paths = installed(&dir);
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(401, json!({}));
    let checked = run_check(&paths, &fake);
    assert_eq!(checked.summary, summary(1, 0));
    assert!(
        checked
            .out
            .contains("FAIL  signed in: Jira rejected the saved email and API token"),
        "{}",
        checked.out
    );
    assert!(
        checked.out.contains("run `sovran_jira install`"),
        "{}",
        checked.out
    );
    assert!(checked.out.contains("skip  projects"), "{}", checked.out);
    assert_eq!(
        fake.requests().len(),
        1,
        "no project checks after the sign-in failed"
    );
    assert_eq!(
        verdict(checked.summary).unwrap_err().to_string(),
        "1 health check failed"
    );
}

#[test]
fn test_an_unreachable_site_fails() {
    let dir = TestDir::new("health-unreachable");
    let paths = installed(&dir);
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .fail(TransportError::Connect("host not found".into()));
    let checked = run_check(&paths, &fake);
    assert_eq!(checked.summary, summary(1, 0));
    assert!(checked.out.contains("host not found"), "{}", checked.out);
}

/// `myself` passes, then the projects answer as scripted by `script`.
fn with_projects(script: impl FnOnce(&FakeJira)) -> Checked {
    let dir = TestDir::new("health-projects");
    let paths = installed(&dir);
    let fake = FakeJira::new();
    myself_ok(&fake);
    script(&fake);
    let checked = run_check(&paths, &fake);
    fake.assert_done();
    checked
}

#[test]
fn test_a_default_project_that_cant_be_browsed_fails() {
    let checked = with_projects(|fake| {
        perms(fake, "ENG", false, false);
        perms(fake, "OPS", true, true);
    });
    assert_eq!(checked.summary, summary(1, 0));
    assert!(
        checked
            .out
            .contains("FAIL  project ENG (default): this account can't browse it"),
        "{}",
        checked.out
    );
    assert!(verdict(checked.summary).is_err());
}

#[test]
fn test_a_default_project_that_errors_fails() {
    let checked = with_projects(|fake| {
        fake.on(Method::Get, "/rest/api/3/mypermissions")
            .query("projectKey", "ENG")
            .reply(
                404,
                json!({"errorMessages": ["No project could be found with key 'ENG'."]}),
            );
        perms(fake, "OPS", true, true);
    });
    assert_eq!(checked.summary, summary(1, 0));
    assert!(
        checked.out.contains("FAIL  project ENG (default): "),
        "{}",
        checked.out
    );
    assert!(
        checked.out.contains("No project could be found"),
        "{}",
        checked.out
    );
}

#[test]
fn test_another_project_that_cant_be_reached_only_warns() {
    let checked = with_projects(|fake| {
        perms(fake, "ENG", true, true);
        perms(fake, "OPS", false, false);
    });
    assert_eq!(checked.summary, summary(0, 1));
    assert!(
        checked
            .out
            .contains("warn  project OPS: this account can't browse it"),
        "{}",
        checked.out
    );
    assert!(
        checked.out.ends_with("Passed, with 1 warning.\n"),
        "{}",
        checked.out
    );
    verdict(checked.summary).unwrap();

    let checked = with_projects(|fake| {
        perms(fake, "ENG", true, true);
        fake.on(Method::Get, "/rest/api/3/mypermissions")
            .query("projectKey", "OPS")
            .reply(500, json!({"errorMessages": ["boom"]}));
    });
    assert_eq!(checked.summary, summary(0, 1));
    assert!(
        checked.out.contains("warn  project OPS: "),
        "{}",
        checked.out
    );
    verdict(checked.summary).unwrap();
}

#[test]
fn test_no_create_permission_only_warns_even_on_the_default() {
    let checked = with_projects(|fake| {
        perms(fake, "ENG", true, false);
        perms(fake, "OPS", true, false);
    });
    assert_eq!(checked.summary, summary(0, 2));
    assert!(
        checked.out.contains(
            "warn  project ENG (default): reachable, but this account can't create issues in it"
        ),
        "{}",
        checked.out
    );
    assert!(
        checked.out.ends_with("Passed, with 2 warnings.\n"),
        "{}",
        checked.out
    );
    verdict(checked.summary).unwrap();
}

#[test]
fn test_failures_and_warnings_together_are_both_counted() {
    let checked = with_projects(|fake| {
        perms(fake, "ENG", false, false);
        perms(fake, "OPS", true, false);
    });
    assert_eq!(checked.summary, summary(1, 1));
    assert!(
        checked.out.ends_with("1 check failed, and 1 warning.\n"),
        "{}",
        checked.out
    );
}

#[test]
fn test_a_captcha_lockout_fails_with_the_browser_fix_not_install() {
    let dir = TestDir::new("health-locked");
    let paths = installed(&dir);
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself").respond(
        crate::jira::Response::json(403, &json!({}))
            .header("X-Seraph-LoginReason", "AUTHENTICATION_DENIED"),
    );
    let checked = run_check(&paths, &fake);
    assert_eq!(checked.summary, summary(1, 0));
    assert!(
        checked
            .out
            .contains("FAIL  signed in: Jira has locked sign-in for this account behind a CAPTCHA"),
        "{}",
        checked.out
    );
    assert!(
        checked
            .out
            .contains(&format!("Sign in to {} once in a browser", config().site)),
        "{}",
        checked.out
    );
    assert!(
        !checked.out.contains("sovran_jira install"),
        "{}",
        checked.out
    );
    assert!(checked.out.contains("skip  projects"), "{}", checked.out);
    assert_eq!(fake.requests().len(), 1);
}
