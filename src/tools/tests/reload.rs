//! The setup is read from disk on every call: rerunning install (a new
//! config, a new token) or breaking the setup takes effect on the next call
//! of the same running server, with no restart.

use super::gate::{Connects, from_dir};
use super::{SITE, call, config, ok};
use crate::config::{Config, test_dir::TestDir};
use crate::jira::fake::FakeJira;
use crate::jira::{Method, TOKEN_REJECTED};
use crate::secret;
use crate::tools::gate::NOT_SET_UP;
use serde_json::json;

const COMMENT: &str = "/rest/api/3/issue/ENG-1/comment";

fn comment() -> serde_json::Value {
    json!({"key": "ENG-1", "body": "Hi"})
}

fn tokens(connects: &Connects) -> Vec<String> {
    connects
        .lock()
        .unwrap()
        .iter()
        .map(|(_, token)| token.clone())
        .collect()
}

fn paths_sent(fake: &FakeJira) -> Vec<(Method, String)> {
    fake.requests()
        .into_iter()
        .map(|r| (r.method, r.path))
        .collect()
}

#[test]
fn test_install_after_start_takes_effect_on_the_next_call() {
    let dir = TestDir::new("reload-install");
    let fake = FakeJira::new();
    let (context, connects) = from_dir(&dir, &fake);

    // Started before anything was set up: gated, nothing sent.
    assert_eq!(ok(call("jira_comment", comment(), &context)), NOT_SET_UP);
    assert!(fake.requests().is_empty());
    assert!(tokens(&connects).is_empty());

    // The user runs install; the agent tries again.
    config().save(&dir.paths()).unwrap();
    secret::write(&dir.paths(), "first").unwrap();
    fake.on(Method::Post, COMMENT)
        .reply(201, json!({"id": "5"}));
    let reply = ok(call("jira_comment", comment(), &context));
    assert_eq!(
        reply,
        format!("Commented on ENG-1 (comment 5).\n{SITE}/browse/ENG-1")
    );
    assert_eq!(*connects.lock().unwrap(), [(config(), "first".to_string())]);
    assert_eq!(paths_sent(&fake), [(Method::Post, COMMENT.to_string())]);
    fake.assert_done();
}

#[test]
fn test_a_new_token_after_a_401_is_used_on_the_next_call() {
    let dir = TestDir::new("reload-token");
    let paths = dir.paths();
    config().save(&paths).unwrap();
    secret::write(&paths, "expired").unwrap();
    let fake = FakeJira::new();
    fake.on(Method::Post, COMMENT).reply(401, json!({}));
    fake.on(Method::Post, COMMENT)
        .reply(201, json!({"id": "6"}));
    let (context, connects) = from_dir(&dir, &fake);

    assert_eq!(
        ok(call("jira_comment", comment(), &context)),
        TOKEN_REJECTED
    );

    // Rerunning install replaces the token, as the 401 reply says.
    secret::write(&paths, "renewed").unwrap();
    let reply = ok(call("jira_comment", comment(), &context));
    assert!(
        reply.starts_with("Commented on ENG-1 (comment 6)."),
        "{reply}"
    );
    assert_eq!(tokens(&connects), ["expired", "renewed"]);
    fake.assert_done();
}

#[test]
fn test_a_changed_config_is_used_on_the_next_call() {
    let dir = TestDir::new("reload-config");
    let paths = dir.paths();
    config().save(&paths).unwrap();
    secret::write(&paths, "t").unwrap();
    let fake = FakeJira::new();
    for id in ["1", "2"] {
        fake.on(Method::Post, COMMENT).reply(201, json!({"id": id}));
    }
    let (context, connects) = from_dir(&dir, &fake);
    ok(call("jira_comment", comment(), &context));

    let moved = Config {
        site: "https://other.atlassian.net".into(),
        ..config()
    };
    moved.save(&paths).unwrap();
    let reply = ok(call("jira_comment", comment(), &context));
    assert!(
        reply.ends_with("https://other.atlassian.net/browse/ENG-1"),
        "{reply}"
    );
    let configs: Vec<Config> = connects
        .lock()
        .unwrap()
        .iter()
        .map(|c| c.0.clone())
        .collect();
    assert_eq!(configs, [config(), moved]);
}

#[test]
fn test_removing_the_setup_gates_the_next_call() {
    let dir = TestDir::new("reload-removed");
    let paths = dir.paths();
    config().save(&paths).unwrap();
    secret::write(&paths, "t").unwrap();
    let fake = FakeJira::new();
    fake.on(Method::Post, COMMENT)
        .reply(201, json!({"id": "1"}));
    let (context, connects) = from_dir(&dir, &fake);
    ok(call("jira_comment", comment(), &context));

    secret::delete(&paths).unwrap();
    assert_eq!(ok(call("jira_comment", comment(), &context)), NOT_SET_UP);
    assert_eq!(tokens(&connects), ["t"]);
    assert_eq!(fake.requests().len(), 1);
}

#[cfg(unix)]
#[test]
fn test_a_token_loosened_after_start_gates_the_next_call() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TestDir::new("reload-loose");
    let paths = dir.paths();
    config().save(&paths).unwrap();
    secret::write(&paths, "t").unwrap();
    let fake = FakeJira::new();
    fake.on(Method::Post, COMMENT)
        .reply(201, json!({"id": "1"}));
    let (context, connects) = from_dir(&dir, &fake);
    ok(call("jira_comment", comment(), &context));

    std::fs::set_permissions(paths.token_file(), std::fs::Permissions::from_mode(0o644)).unwrap();
    let reply = ok(call("jira_comment", comment(), &context));
    assert!(reply.contains("chmod 600"), "{reply}");
    assert_eq!(tokens(&connects), ["t"]);
    assert_eq!(fake.requests().len(), 1);
}
