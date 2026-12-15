//! When a reply carries no setup note: the setup the agent was told, a
//! change to what the instructions don't show, a failed reply, and a context
//! that doesn't track it.

use super::stale_tests::*;
use super::*;
use crate::config::test_dir::TestDir;
use crate::jira::Method;
use crate::jira::fake::FakeJira;
use crate::secret;
use crate::tools::CommentTool;
use crate::tools::gate::NOT_SET_UP;
use serde_json::json;

#[test]
fn test_the_setup_the_instructions_described_adds_nothing() {
    let dir = TestDir::new("stale-unchanged");
    install(&dir, &config(), "s3cret");
    let fake = FakeJira::new();
    let context = context(&dir, &fake, Some(Described::of(&config())));
    for _ in 0..3 {
        expect_comment(&fake);
        assert_eq!(texts(&comment(&context)), [COMMENTED]);
    }
    assert_eq!(project_searches(&fake), 0);
    fake.assert_done();
}

/// The email and token aren't in the instructions; changing them says
/// nothing new to the agent.
#[test]
fn test_a_new_email_or_token_adds_nothing() {
    let dir = TestDir::new("stale-credentials");
    let fake = FakeJira::new();
    let context = context(&dir, &fake, Some(Described::of(&config())));
    let other = Config {
        email: "else@acme.com".into(),
        ..config()
    };
    install(&dir, &other, "n3w");
    expect_comment(&fake);
    assert_eq!(texts(&comment(&context)), [COMMENTED]);
    assert_eq!(project_searches(&fake), 0);
}

/// A gate, bad arguments, a Jira error and a refused token reply as they
/// always do, and the note waits for the next reply that works.
#[test]
fn test_failed_replies_carry_no_note_and_keep_it_for_the_next_success() {
    let dir = TestDir::new("stale-failures");
    let fake = FakeJira::new();
    let context = context(&dir, &fake, None);
    install(&dir, &config(), "s3cret");

    let bad_args = CommentTool.call(json!({"key": "ENG-1"}), &context);
    assert!(bad_args.is_error);
    assert_eq!(bad_args.content.len(), 1);

    fake.on(Method::Post, "/rest/api/3/issue/ENG-1/comment")
        .reply(404, json!({"errorMessages": ["Issue does not exist"]}));
    let missing = comment(&context);
    assert!(missing.is_error);
    assert_eq!(missing.content.len(), 1);

    fake.on(Method::Post, "/rest/api/3/issue/ENG-1/comment")
        .reply(401, json!({}));
    let refused = comment(&context);
    assert!(!refused.is_error);
    assert_eq!(texts(&refused), [crate::jira::TOKEN_REJECTED]);

    std::fs::remove_file(dir.paths().token_file()).unwrap();
    assert_eq!(texts(&comment(&context)), [NOT_SET_UP]);
    assert_eq!(project_searches(&fake), 0);

    secret::write(&dir.paths(), "s3cret").unwrap();
    expect_comment(&fake);
    expect_names(&fake, &[("ENG", "Engineering"), ("OPS", "Operations")]);
    assert_eq!(comment(&context).content.len(), 2);
    fake.assert_done();
}

/// Gated between two calls with the setup the instructions described: the
/// agent already knows it, so nothing is added when it comes back.
#[test]
fn test_a_gate_in_between_the_same_setup_adds_nothing() {
    let dir = TestDir::new("stale-gate-between");
    install(&dir, &config(), "s3cret");
    let fake = FakeJira::new();
    let context = context(&dir, &fake, Some(Described::of(&config())));
    std::fs::remove_file(dir.paths().config_file()).unwrap();
    assert_eq!(texts(&comment(&context)), [NOT_SET_UP]);
    config().save(&dir.paths()).unwrap();
    expect_comment(&fake);
    assert_eq!(texts(&comment(&context)), [COMMENTED]);
    assert_eq!(project_searches(&fake), 0);
}

/// A context that wasn't told what the instructions said (tests, and any
/// caller of `from_paths` alone) never notes.
#[test]
fn test_an_untracked_context_never_notes() {
    let dir = TestDir::new("stale-untracked");
    install(&dir, &config(), "s3cret");
    let fake = FakeJira::new();
    let clients = fake.clone();
    let context = AppContext::from_paths(Ok(dir.paths()), move |_, _| clients.client());
    expect_comment(&fake);
    assert_eq!(texts(&comment(&context)), [COMMENTED]);

    let fixed = AppContext::ready(config(), fake.client());
    expect_comment(&fake);
    assert_eq!(texts(&comment(&fixed)), [COMMENTED]);
    assert_eq!(project_searches(&fake), 0);
}
