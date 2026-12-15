//! `jira_attach`'s config-directory refusal through the tool and its
//! [`AppContext`]: a context read from disk protects the directory it reads,
//! a ready one protects what it is given with
//! [`AppContext::protecting`], and a refusal sends Jira nothing.
#![cfg(unix)]

use super::gate::from_dir;
use super::{config, err, ok, ready};
use crate::config::ConfigError;
use crate::config::test_dir::TestDir;
use crate::jira::fake::FakeJira;
use crate::jira::{FilePart, Method, Request};
use crate::secret;
use crate::server::AppContext;
use crate::tools::AttachTool;
use crate::tools::protect::refusal;
use serde_json::json;
use sml_mcps::CallToolResult;
use std::path::{Path, PathBuf};

const UPLOAD: &str = "/rest/api/3/issue/ENG-1/attachments";

fn attach(context: &AppContext, path: &Path) -> CallToolResult {
    AttachTool.call(
        json!({"key": "ENG-1", "path": path.to_str().unwrap()}),
        context,
    )
}

/// `dir`, set up the way `install` leaves it: a config and a token.
fn installed(label: &str) -> (TestDir, PathBuf) {
    let dir = TestDir::new(label);
    config().save(&dir.paths()).unwrap();
    secret::write(&dir.paths(), "s3cret").unwrap();
    let state = std::fs::canonicalize(dir.paths().dir()).unwrap();
    (dir, state)
}

#[test]
fn test_a_context_from_disk_refuses_its_own_token_and_config_and_sends_nothing() {
    let (dir, state) = installed("protect-tool-disk");
    let fake = FakeJira::new();
    let (context, _) = from_dir(&dir, &fake);
    let configured = dir.paths().dir().to_path_buf();
    for name in ["token", "config.toml"] {
        let reply = err(attach(&context, &configured.join(name)));
        assert_eq!(reply, refusal(&state.join(name), &configured));
    }
    assert_eq!(fake.requests(), Vec::<Request>::new());
}

#[test]
fn test_a_context_from_disk_still_uploads_a_file_beside_its_dir() {
    let (dir, _) = installed("protect-tool-beside");
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let sibling = root.join("state-other");
    std::fs::create_dir_all(&sibling).unwrap();
    let file = sibling.join("notes.txt");
    std::fs::write(&file, "hello").unwrap();
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD).reply(
        200,
        json!([{"id": "10001", "filename": "notes.txt", "size": 5}]),
    );
    let (context, _) = from_dir(&dir, &fake);
    let reply = ok(attach(&context, &file));
    assert!(reply.starts_with(&format!("Attached {} to ENG-1", file.display())));
    assert_eq!(
        fake.requests(),
        [Request::new(Method::Post, UPLOAD)
            .header("X-Atlassian-Token", "no-check")
            .file(FilePart {
                file_name: "notes.txt".into(),
                bytes: b"hello".to_vec(),
            })]
    );
    fake.assert_done();
}

#[test]
fn test_a_ready_context_refuses_what_it_protects_and_sends_nothing() {
    let (dir, state) = installed("protect-tool-ready");
    let link = std::fs::canonicalize(dir.path()).unwrap().join("link");
    std::os::unix::fs::symlink(state.join("token"), &link).unwrap();
    let fake = FakeJira::new();
    let context = ready(&fake).protecting(dir.paths().dir());
    let result = attach(&context, &link);
    assert!(result.is_error);
    assert_eq!(
        err(result),
        format!(
            "{} is in sovran_jira's config directory ({}), which holds the Jira API token; \
             files from there can't be attached. Nothing was uploaded.",
            state.join("token").display(),
            dir.paths().dir().display()
        )
    );
    assert_eq!(fake.requests(), Vec::<Request>::new());
}

#[test]
fn test_a_ready_context_without_protecting_checks_no_directory() {
    let (dir, state) = installed("protect-tool-unprotected");
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD).reply(
        200,
        json!([{"id": "10001", "filename": "config.toml", "size": 1}]),
    );
    let context = ready(&fake);
    assert!(context.protected_dirs().is_empty());
    ok(attach(&context, &state.join("config.toml")));
    fake.assert_done();
    drop(dir);
}

#[test]
fn test_no_home_is_gated_before_any_path_is_looked_at() {
    // With no `$HOME` there is no config directory to protect, and there
    // doesn't need to be: every tool is gated, so nothing is uploaded.
    let dir = TestDir::new("protect-tool-nohome");
    let file = dir.path().join("notes.txt");
    std::fs::write(&file, "hello").unwrap();
    let fake = FakeJira::new();
    let context =
        AppContext::from_paths(Err(ConfigError::NoHome), |_, _| panic!("must not connect"));
    assert!(context.protected_dirs().is_empty());
    let expected = context.session().err().expect("gated");
    let result = attach(&context, &file);
    assert!(!result.is_error);
    assert_eq!(super::text(&result), expected);
    assert_eq!(fake.requests(), Vec::<Request>::new());
}

#[test]
fn test_protected_dirs_lists_the_config_dir_then_each_added() {
    let dir = TestDir::new("protect-tool-list");
    let fake = FakeJira::new();
    let (context, _) = from_dir(&dir, &fake);
    let configured = dir.paths().dir().to_path_buf();
    assert_eq!(context.protected_dirs(), [configured.as_path()]);
    let context = context.protecting("/extra/one").protecting("/extra/two");
    assert_eq!(
        context.protected_dirs(),
        [
            configured.as_path(),
            Path::new("/extra/one"),
            Path::new("/extra/two")
        ]
    );
    let context = AppContext::ready(config(), fake.client()).protecting("/a");
    assert_eq!(context.protected_dirs(), [Path::new("/a")]);
    assert!(AppContext::not_set_up().protected_dirs().is_empty());
    let gated = AppContext::gated("no").protecting("/b");
    assert_eq!(gated.protected_dirs(), [Path::new("/b")]);
}
