//! `jira_attach`: the path checks that come before any upload, the upload
//! request itself, and what the reply says.

use super::{FIXTURE, err, ok, ready};
use crate::config::test_dir::TestDir;
use crate::jira::fake::FakeJira;
use crate::jira::{FilePart, Method, Request};
use crate::tools::AttachTool;
use crate::tools::attach::MAX_UPLOAD;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Tool};
use std::path::{Path, PathBuf};

const UPLOAD: &str = "/rest/api/3/issue/ENG-1/attachments";

fn attach(fake: &FakeJira, path: &Path) -> CallToolResult {
    AttachTool.call(
        json!({"key": "ENG-1", "path": path.to_str().unwrap()}),
        &ready(fake),
    )
}

/// Jira's reply to an upload: the attachments it created.
fn created(name: &str, size: u64) -> Value {
    json!([{"id": "10001", "filename": name, "size": size, "mimeType": "text/plain"}])
}

fn upload_request(name: &str, bytes: &[u8]) -> Request {
    Request::new(Method::Post, UPLOAD)
        .header("X-Atlassian-Token", "no-check")
        .file(FilePart {
            file_name: name.into(),
            bytes: bytes.to_vec(),
        })
}

/// `dir` with every symlink resolved (macOS's temp dir is behind one).
fn real(dir: &TestDir) -> PathBuf {
    std::fs::canonicalize(dir.path()).unwrap()
}

#[test]
fn test_uploads_the_file_as_multipart_with_the_no_check_header() {
    let dir = TestDir::new("attach-ok");
    let path = real(&dir).join("notes.txt");
    std::fs::write(&path, "hello").unwrap();
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD)
        .reply(200, created("notes.txt", 5));
    let reply = ok(attach(&fake, &path));
    assert_eq!(
        reply,
        format!(
            "Attached {} to ENG-1: notes.txt (5 bytes, ID 10001).",
            path.display()
        )
    );
    assert_eq!(fake.requests(), [upload_request("notes.txt", b"hello")]);
    fake.assert_done();
}

#[test]
fn test_a_symlink_is_resolved_first_and_the_reply_names_the_real_file() {
    let dir = TestDir::new("attach-link");
    let target = real(&dir).join("real.txt");
    std::fs::write(&target, "data").unwrap();
    let link = real(&dir).join("shortcut.txt");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD)
        .reply(200, created("real.txt", 4));
    let reply = ok(attach(&fake, &link));
    assert_eq!(
        reply,
        format!(
            "Attached {} to ENG-1: real.txt (4 bytes, ID 10001). ({} led to that file.)",
            target.display(),
            link.display()
        )
    );
    assert_eq!(fake.requests(), [upload_request("real.txt", b"data")]);
}

#[test]
fn test_a_path_through_dot_dot_is_resolved_too() {
    let dir = TestDir::new("attach-dots");
    std::fs::create_dir(real(&dir).join("sub")).unwrap();
    let target = real(&dir).join("a.txt");
    std::fs::write(&target, "x").unwrap();
    let given = real(&dir).join("sub/../a.txt");
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD)
        .reply(200, created("a.txt", 1));
    let reply = ok(attach(&fake, &given));
    assert!(
        reply.starts_with(&format!("Attached {} to ENG-1", target.display())),
        "{reply}"
    );
}

#[test]
fn test_a_symlink_to_a_directory_is_refused_as_a_directory() {
    let dir = TestDir::new("attach-linkdir");
    let link = real(&dir).join("folder-link");
    std::os::unix::fs::symlink(real(&dir), &link).unwrap();
    let fake = FakeJira::new();
    let message = err(attach(&fake, &link));
    assert_eq!(
        message,
        format!(
            "{} is a directory; only a regular file can be attached",
            real(&dir).display()
        )
    );
    assert_eq!(fake.requests(), []);
}

#[test]
fn test_relative_paths_are_refused_before_anything_is_read_or_sent() {
    for path in [
        "notes.txt",
        "./notes.txt",
        "../notes.txt",
        "~/notes.txt",
        "",
    ] {
        let fake = FakeJira::new();
        let result = AttachTool.call(json!({"key": "ENG-1", "path": path}), &ready(&fake));
        let message = err(result);
        assert!(
            message.contains("absolute path") || message.contains("`path`"),
            "{path:?}: {message}"
        );
        assert_eq!(fake.requests(), [], "{path:?}");
    }
}

#[test]
fn test_directories_missing_files_and_devices_are_refused() {
    let dir = TestDir::new("attach-bad");
    let missing = real(&dir).join("missing.txt");
    let fake = FakeJira::new();

    let message = err(attach(&fake, &real(&dir)));
    assert_eq!(
        message,
        format!(
            "{} is a directory; only a regular file can be attached",
            real(&dir).display()
        )
    );
    let message = err(attach(&fake, &missing));
    assert!(
        message.starts_with(&format!("Can't use {}: ", missing.display())),
        "{message}"
    );
    let message = err(attach(&fake, Path::new("/dev/null")));
    assert_eq!(
        message,
        "/dev/null is not a regular file; only a regular file can be attached"
    );
    assert_eq!(fake.requests(), []);
}

#[test]
fn test_a_dangling_symlink_is_refused() {
    let dir = TestDir::new("attach-dangling");
    let link = real(&dir).join("dangling");
    std::os::unix::fs::symlink(real(&dir).join("gone"), &link).unwrap();
    let fake = FakeJira::new();
    let message = err(attach(&fake, &link));
    assert!(message.starts_with("Can't use "), "{message}");
    assert_eq!(fake.requests(), []);
}

#[test]
fn test_a_file_over_25_mb_is_refused_before_upload() {
    let dir = TestDir::new("attach-big");
    let path = real(&dir).join("big.bin");
    // Sparse: the size is set without writing 25 MB.
    std::fs::File::create(&path)
        .unwrap()
        .set_len(MAX_UPLOAD + 1)
        .unwrap();
    let fake = FakeJira::new();
    let message = err(attach(&fake, &path));
    assert_eq!(
        message,
        format!(
            "{} is 25.0 MB; sovran_jira attaches files of up to 25.0 MB. Nothing was uploaded.",
            path.display()
        )
    );
    assert_eq!(fake.requests(), []);
}

#[test]
fn test_a_file_of_exactly_25_mb_is_uploaded() {
    let dir = TestDir::new("attach-limit");
    let path = real(&dir).join("limit.bin");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(MAX_UPLOAD)
        .unwrap();
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD)
        .reply(200, created("limit.bin", MAX_UPLOAD));
    ok(attach(&fake, &path));
    let sent = fake.requests();
    assert_eq!(
        sent[0].file.as_ref().unwrap().bytes.len() as u64,
        MAX_UPLOAD
    );
}

#[test]
fn test_an_empty_file_is_uploaded() {
    let dir = TestDir::new("attach-empty");
    let path = real(&dir).join("empty.txt");
    std::fs::write(&path, "").unwrap();
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD)
        .reply(200, created("empty.txt", 0));
    let reply = ok(attach(&fake, &path));
    assert!(reply.ends_with("empty.txt (0 bytes, ID 10001)."), "{reply}");
}

#[test]
fn test_jiras_refusal_is_reported_with_the_path() {
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD).reply(
        413,
        json!({"errorMessages": ["The file is larger than the attachment limit"]}),
    );
    let message = err(AttachTool.call(json!({"key": "ENG-1", "path": FIXTURE}), &ready(&fake)));
    let resolved = std::fs::canonicalize(FIXTURE).unwrap();
    assert_eq!(
        message,
        format!(
            "attaching {} to ENG-1: Jira returned 413: The file is larger than the \
             attachment limit",
            resolved.display()
        )
    );
}

#[test]
fn test_attachments_disabled_on_the_site_is_jiras_error() {
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD)
        .reply(403, json!({"errorMessages": ["Attachments are disabled."]}));
    let message = err(AttachTool.call(json!({"key": "ENG-1", "path": FIXTURE}), &ready(&fake)));
    assert!(message.contains("attaching "), "{message}");
}

#[test]
fn test_an_unexpected_reply_shape_still_names_the_file() {
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD).reply(200, json!([]));
    let reply = ok(AttachTool.call(json!({"key": "ENG-1", "path": FIXTURE}), &ready(&fake)));
    let resolved = std::fs::canonicalize(FIXTURE).unwrap();
    let size = std::fs::metadata(FIXTURE).unwrap().len();
    assert_eq!(
        reply,
        format!("Attached {} to ENG-1: {size} bytes.", resolved.display())
    );
}

#[test]
fn test_raw_returns_jiras_json() {
    let fake = FakeJira::new();
    let body = created("attach.txt", 3);
    fake.on(Method::Post, UPLOAD).reply(200, body.clone());
    let reply = ok(AttachTool.call(
        json!({"key": "ENG-1", "path": FIXTURE, "raw": true}),
        &ready(&fake),
    ));
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap(), body);
}

#[test]
fn test_a_bad_issue_key_sends_nothing() {
    let fake = FakeJira::new();
    let message = err(AttachTool.call(json!({"key": "not a key", "path": FIXTURE}), &ready(&fake)));
    assert!(message.contains("key"), "{message}");
    assert_eq!(fake.requests(), []);
}

#[test]
fn test_the_description_says_only_files_the_user_asked_for() {
    let description = AttachTool.description();
    assert!(
        description.contains("Only attach a file the user"),
        "{description}"
    );
    assert!(AttachTool.annotations().is_none_or(|a| !a.destructive_hint));
}
