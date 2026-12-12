//! The gate: with the config missing, the token missing or unusable, every
//! tool replies with the message, not as an error, and sends nothing.

use super::{call, config, ok, valid_args};
use crate::config::Config;
use crate::config::test_dir::TestDir;
use crate::jira::fake::FakeJira;
use crate::secret;
use crate::server::AppContext;
use crate::tools::TOOL_NAMES;
use crate::tools::gate::NOT_SET_UP;
use std::sync::{Arc, Mutex};

#[test]
fn test_the_not_set_up_message_is_the_plans() {
    assert_eq!(
        NOT_SET_UP,
        "sovran_jira hasn't been set up on this computer yet. Ask the user to run \
         sovran_jira install in a terminal and follow the prompts, then try again."
    );
}

/// Every config and token a context's connect hook was handed, in order.
pub(super) type Connects = Arc<Mutex<Vec<(Config, String)>>>;

/// A context reading `dir` on every call, with a connect hook that records
/// what it was handed and returns `fake`'s client.
pub(super) fn from_dir(dir: &TestDir, fake: &FakeJira) -> (AppContext, Connects) {
    let connects = Connects::default();
    let (seen, fake) = (connects.clone(), fake.clone());
    let context = AppContext::from_paths(Ok(dir.paths()), move |config, token| {
        seen.lock()
            .unwrap()
            .push((config.clone(), token.to_string()));
        fake.client()
    });
    (context, connects)
}

fn connected(connects: &Connects) -> bool {
    !connects.lock().unwrap().is_empty()
}

/// Every tool, given valid arguments, replies `expected` without an error
/// flag and sends no request.
#[track_caller]
fn assert_gated(context: &AppContext, fake: &FakeJira, expected: &str) {
    for name in TOOL_NAMES {
        let reply = ok(call(name, valid_args(name), context));
        assert_eq!(reply, expected, "{name}");
        // Bad arguments too: the gate comes before argument checks.
        let reply = ok(call(name, serde_json::json!({"bogus": 1}), context));
        assert_eq!(reply, expected, "{name} with bad arguments");
    }
    assert!(fake.requests().is_empty(), "{:?}", fake.requests());
}

#[test]
fn test_config_missing_gates_every_tool() {
    let dir = TestDir::new("gate-no-config");
    secret::write(&dir.paths(), "token").unwrap();
    let fake = FakeJira::new();
    let (context, connects) = from_dir(&dir, &fake);
    assert_gated(&context, &fake, NOT_SET_UP);
    assert!(!connected(&connects));
}

#[test]
fn test_token_missing_gates_every_tool() {
    let dir = TestDir::new("gate-no-token");
    config().save(&dir.paths()).unwrap();
    let fake = FakeJira::new();
    let (context, connects) = from_dir(&dir, &fake);
    assert_gated(&context, &fake, NOT_SET_UP);
    assert!(!connected(&connects));
}

#[test]
fn test_nothing_at_all_gates_every_tool() {
    let dir = TestDir::new("gate-empty");
    let fake = FakeJira::new();
    let (context, connects) = from_dir(&dir, &fake);
    assert_gated(&context, &fake, NOT_SET_UP);
    assert!(!connected(&connects));
}

#[cfg(unix)]
#[test]
fn test_loose_token_gates_every_tool_with_the_chmod_fix() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TestDir::new("gate-loose");
    let paths = dir.paths();
    config().save(&paths).unwrap();
    secret::write(&paths, "token").unwrap();
    std::fs::set_permissions(paths.token_file(), std::fs::Permissions::from_mode(0o644)).unwrap();

    let fake = FakeJira::new();
    let (context, connects) = from_dir(&dir, &fake);
    let expected = context.session().err().expect("gated");
    assert!(
        expected.starts_with("sovran_jira can't use its saved Jira API token."),
        "{expected}"
    );
    assert!(
        expected.contains(&format!("chmod 600 {}", paths.token_file().display())),
        "{expected}"
    );
    assert_gated(&context, &fake, &expected);
    assert!(!connected(&connects));
}

#[test]
fn test_invalid_config_gates_with_the_config_error() {
    let dir = TestDir::new("gate-bad-config");
    let paths = dir.paths();
    secret::write(&paths, "token").unwrap();
    std::fs::write(paths.config_file(), "site = 3\n").unwrap();

    let fake = FakeJira::new();
    let (context, connects) = from_dir(&dir, &fake);
    let expected = context.session().err().expect("gated");
    assert!(
        expected.starts_with("sovran_jira can't use its saved setup."),
        "{expected}"
    );
    assert!(
        expected.contains("rerun `sovran_jira install`"),
        "{expected}"
    );
    assert_gated(&context, &fake, &expected);
    assert!(!connected(&connects));
}

#[test]
fn test_no_home_gates_with_the_config_error() {
    let fake = FakeJira::new();
    let context = AppContext::from_paths(Err(crate::config::ConfigError::NoHome), |_, _| {
        panic!("must not connect")
    });
    let expected = context.session().err().expect("gated");
    assert!(expected.contains("$HOME is not set"), "{expected}");
    assert_gated(&context, &fake, &expected);
}

#[test]
fn test_config_and_token_present_connects_with_them() {
    let dir = TestDir::new("gate-ready");
    let paths = dir.paths();
    config().save(&paths).unwrap();
    secret::write(&paths, "s3cret").unwrap();

    let fake = FakeJira::new();
    let (context, connects) = from_dir(&dir, &fake);
    let session = context.session().expect("ready");
    assert_eq!(session.config, config());
    assert_eq!(
        *connects.lock().unwrap(),
        [(config(), "s3cret".to_string())]
    );
}
