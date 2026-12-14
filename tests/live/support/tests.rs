//! The harness itself, offline: these run in plain `cargo test` whatever the
//! environment, so the cleanup and key parsing the live tests rely on are
//! proven without a site.

use super::{Cleanup, PREFIX, created_key, poll, run_id};
use serde_json::json;
use sovran_jira::jira::fake::FakeJira;
use sovran_jira::jira::{Method, Request};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

fn delete(key: &str) -> Request {
    Request::delete(format!("/rest/api/3/issue/{key}")).query("deleteSubtasks", "true")
}

#[test]
fn test_created_key_reads_every_create_reply_shape() {
    let cases = [
        (
            "Created ENG-12 (Task): x\nhttps://a/browse/ENG-12",
            Some("ENG-12"),
        ),
        ("Created ENG-13 (Subtask) under ENG-12: x", Some("ENG-13")),
        (
            "Created A_B2-7, but Jira shows no parent on it",
            Some("A_B2-7"),
        ),
        (
            r#"{"id": "10001", "key": "ENG-14", "self": "x"}"#,
            Some("ENG-14"),
        ),
        (r#"{"id": "10001"}"#, None),
        ("creating the issue in ENG: Jira returned 400", None),
        ("Created nothing", None),
        ("Created ENG- (Task)", None),
        ("Created -12 (Task)", None),
    ];
    for (reply, expected) in cases {
        assert_eq!(created_key(reply).as_deref(), expected, "{reply}");
    }
}

#[test]
fn test_cleanup_deletes_newest_first_with_subtasks() {
    let fake = FakeJira::new();
    for key in ["ENG-3", "ENG-2", "ENG-1"] {
        fake.on(Method::Delete, &format!("/rest/api/3/issue/{key}"))
            .reply(204, json!(null));
    }
    let cleanup = Cleanup::new(fake.client());
    cleanup.record("ENG-1");
    cleanup.record("ENG-2");
    cleanup.record("ENG-1");
    cleanup.record("ENG-3");
    assert_eq!(cleanup.keys(), ["ENG-1", "ENG-2", "ENG-3"]);
    drop(cleanup);
    assert_eq!(
        fake.requests(),
        [delete("ENG-3"), delete("ENG-2"), delete("ENG-1")]
    );
    fake.assert_done();
}

#[test]
fn test_cleanup_counts_an_already_deleted_issue_as_deleted() {
    let fake = FakeJira::new();
    fake.on(Method::Delete, "/rest/api/3/issue/ENG-2")
        .reply(404, json!({"errorMessages": ["Issue does not exist"]}));
    fake.on(Method::Delete, "/rest/api/3/issue/ENG-1")
        .reply(204, json!(null));
    let cleanup = Cleanup::new(fake.client());
    cleanup.record("ENG-1");
    cleanup.record("ENG-2");
    drop(cleanup);
    fake.assert_done();
}

#[test]
fn test_cleanup_failure_fails_the_test_after_trying_every_key() {
    let fake = FakeJira::new();
    fake.on(Method::Delete, "/rest/api/3/issue/ENG-2")
        .reply(403, json!({"errorMessages": ["No permission"]}));
    fake.on(Method::Delete, "/rest/api/3/issue/ENG-1")
        .reply(204, json!(null));
    let cleanup = Cleanup::new(fake.client());
    cleanup.record("ENG-1");
    cleanup.record("ENG-2");
    let panic = catch_unwind(AssertUnwindSafe(|| drop(cleanup))).expect_err("should fail");
    let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(message.contains("deleting ENG-2"), "{message}");
    assert!(message.contains("No permission"), "{message}");
    fake.assert_done();
}

#[test]
fn test_cleanup_during_a_panic_still_deletes_without_aborting() {
    let fake = FakeJira::new();
    fake.on(Method::Delete, "/rest/api/3/issue/ENG-1")
        .reply(500, json!({"errorMessages": ["boom"]}));
    let fake_in = fake.clone();
    let panic = catch_unwind(AssertUnwindSafe(move || {
        let cleanup = Cleanup::new(fake_in.client());
        cleanup.record("ENG-1");
        panic!("the test failed");
    }))
    .expect_err("should propagate the test's own panic");
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"the test failed"));
    fake.assert_done();
}

#[test]
fn test_cleanup_with_nothing_recorded_sends_nothing() {
    let fake = FakeJira::new();
    drop(Cleanup::new(fake.client()));
    assert!(fake.requests().is_empty());
}

#[test]
fn test_run_id_is_one_stable_alphanumeric_word() {
    let id = run_id();
    assert_eq!(id, run_id());
    assert!(id.starts_with('r') && id.contains('p'), "{id}");
    assert!(id.chars().all(|c| c.is_ascii_alphanumeric()), "{id}");
    assert!(PREFIX.starts_with('['));
}

#[test]
fn test_poll_returns_as_soon_as_the_probe_finds_it() {
    let mut tries = 0;
    let found = poll("the third try", Duration::from_secs(10), || {
        tries += 1;
        (tries == 3).then_some(tries)
    });
    assert_eq!(found, 3);
}

#[test]
fn test_poll_gives_up_at_the_deadline() {
    let panic = catch_unwind(|| poll::<()>("nothing", Duration::ZERO, || None))
        .expect_err("should give up");
    let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(message.contains("waiting for nothing"), "{message}");
}
