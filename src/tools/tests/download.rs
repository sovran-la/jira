//! `jira_attachment` downloads: where the file goes, that nothing is
//! overwritten, the size limit, and that a failed download leaves nothing
//! that looks finished. Every test downloads into its own scratch folder.

use super::attachment::{ISSUE, list_request, ready_in, run, with_attachments};
use super::confirmer::Scripted;
use super::{config, err, ok};
use crate::config::test_dir::TestDir;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, Response, TransportError};
use crate::server::AppContext;
use crate::tools::AttachmentTool;
use crate::tools::download::MAX_DOWNLOAD;
use serde_json::{Value, json};
use sml_mcps::CallToolResult;
use std::path::Path;

const CONTENT: &str = "/rest/api/3/attachment/content/10001";

fn named(filename: &str, size: Option<u64>) -> Value {
    let mut attachment = json!({"id": "10001", "filename": filename});
    if let Some(size) = size {
        attachment["size"] = json!(size);
    }
    with_attachments(json!([attachment]))
}

/// ENG-1 has `filename` with `body` as its content.
fn script(fake: &FakeJira, filename: &str, body: &[u8]) {
    fake.on(Method::Get, ISSUE)
        .reply(200, named(filename, Some(body.len() as u64)));
    fake.on(Method::Get, CONTENT)
        .respond(Response::new(200, body.to_vec()));
}

fn download(fake: &FakeJira, dir: &Path) -> CallToolResult {
    run(
        fake,
        dir,
        json!({"key": "ENG-1", "action": "download", "id": "10001"}),
        &Scripted::unable(),
    )
}

#[test]
fn test_downloads_into_the_issue_folder_and_names_the_full_path() {
    let dir = TestDir::new("download-ok");
    let fake = FakeJira::new();
    script(&fake, "report.pdf", b"%PDF-1.7 data");
    let reply = ok(download(&fake, dir.path()));
    let path = dir.path().join("ENG-1").join("report.pdf");
    assert_eq!(
        reply,
        format!(
            "Downloaded report.pdf (13 bytes) from ENG-1 to {}",
            path.display()
        )
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"%PDF-1.7 data");
    assert_eq!(fake.requests(), [list_request(), Request::get(CONTENT)]);
    assert_eq!(TestDir::names_in(&dir.path().join("ENG-1")), ["report.pdf"]);
}

#[test]
fn test_a_second_download_never_overwrites_the_first() {
    let dir = TestDir::new("download-twice");
    for body in [&b"first"[..], b"second", b"third"] {
        let fake = FakeJira::new();
        script(&fake, "report.pdf", body);
        ok(download(&fake, dir.path()));
    }
    let folder = dir.path().join("ENG-1");
    assert_eq!(
        TestDir::names_in(&folder),
        ["report (2).pdf", "report (3).pdf", "report.pdf"]
    );
    assert_eq!(std::fs::read(folder.join("report.pdf")).unwrap(), b"first");
    assert_eq!(
        std::fs::read(folder.join("report (3).pdf")).unwrap(),
        b"third"
    );
}

#[test]
fn test_jiras_file_name_is_sanitised_before_it_touches_the_disk() {
    for (filename, saved) in [
        ("../../escape.txt", "escape.txt"),
        ("/etc/passwd", "passwd"),
        ("..", "attachment"),
        (".", "attachment"),
        ("", "attachment"),
        ("a\\b\\c.txt", "c.txt"),
        ("bad\u{0}name\n.txt", "bad_name_.txt"),
    ] {
        let dir = TestDir::new("download-names");
        let fake = FakeJira::new();
        script(&fake, filename, b"x");
        let reply = ok(download(&fake, dir.path()));
        let path = dir.path().join("ENG-1").join(saved);
        assert!(
            reply.ends_with(&path.display().to_string()),
            "{filename:?}: {reply}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"x", "{filename:?}");
        assert_eq!(TestDir::names_in(dir.path()), ["ENG-1"], "{filename:?}");
    }
}

#[test]
fn test_a_listed_size_over_the_limit_is_refused_without_downloading() {
    let dir = TestDir::new("download-listed-big");
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .reply(200, named("huge.iso", Some(MAX_DOWNLOAD + 1)));
    let message = err(download(&fake, dir.path()));
    assert_eq!(
        message,
        "huge.iso is 100.0 MB; sovran_jira downloads files of up to 100.0 MB. Nothing was \
         kept; open it in Jira instead."
    );
    assert_eq!(fake.requests(), [list_request()]);
    assert!(TestDir::names_in(dir.path()).is_empty());
}

#[test]
fn test_a_download_that_passes_the_limit_is_stopped_and_removed() {
    // Jira lists no size (or a wrong one); the stream itself is cut off.
    for listed in [None, Some(4)] {
        let dir = TestDir::new("download-stream-big");
        let fake = FakeJira::new();
        fake.on(Method::Get, ISSUE)
            .reply(200, named("big.bin", listed));
        fake.on(Method::Get, CONTENT)
            .respond(Response::new(200, vec![7u8; 11]));
        let tool = AttachmentTool {
            download_limit: 10,
            home: None,
        };
        let message = err(tool.call(
            json!({"key": "ENG-1", "action": "download", "id": "10001"}),
            &ready_in(&fake, dir.path()),
            &Scripted::unable(),
        ));
        assert_eq!(
            message,
            "big.bin is larger than 10 bytes; sovran_jira downloads files of up to 10 bytes. \
             Nothing was kept; open it in Jira instead.",
            "{listed:?}"
        );
        assert!(
            TestDir::names_in(&dir.path().join("ENG-1")).is_empty(),
            "no partial file is left: {:?}",
            TestDir::names_in(&dir.path().join("ENG-1"))
        );
    }
}

#[test]
fn test_a_download_of_exactly_the_limit_is_kept() {
    let dir = TestDir::new("download-at-limit");
    let fake = FakeJira::new();
    script(&fake, "ten.bin", &[1u8; 10]);
    let tool = AttachmentTool {
        download_limit: 10,
        home: None,
    };
    ok(tool.call(
        json!({"key": "ENG-1", "action": "download", "id": "10001"}),
        &ready_in(&fake, dir.path()),
        &Scripted::unable(),
    ));
    assert_eq!(
        std::fs::read(dir.path().join("ENG-1/ten.bin")).unwrap(),
        [1u8; 10]
    );
}

#[test]
fn test_a_short_download_is_removed_not_left_looking_complete() {
    let dir = TestDir::new("download-short");
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .reply(200, named("cut.bin", Some(100)));
    fake.on(Method::Get, CONTENT)
        .respond(Response::new(200, vec![0u8; 40]));
    let message = err(download(&fake, dir.path()));
    assert_eq!(
        message,
        "The download of cut.bin stopped at 40 of 100 bytes, so it was removed. Try again."
    );
    assert!(TestDir::names_in(&dir.path().join("ENG-1")).is_empty());
}

#[test]
fn test_a_failed_download_leaves_nothing_behind() {
    let dir = TestDir::new("download-failed");
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .reply(200, named("a.txt", Some(3)));
    fake.on(Method::Get, CONTENT)
        .fail(TransportError::Connect("connection reset".into()));
    let message = err(download(&fake, dir.path()));
    assert_eq!(
        message,
        "downloading a.txt from ENG-1: couldn't reach Jira (could not connect: connection \
         reset)"
    );
    assert!(TestDir::names_in(&dir.path().join("ENG-1")).is_empty());

    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .reply(200, named("a.txt", Some(3)));
    fake.on(Method::Get, CONTENT)
        .reply(404, json!({"errorMessages": ["Attachment not found"]}));
    let message = err(download(&fake, dir.path()));
    assert_eq!(
        message,
        "downloading a.txt from ENG-1: Attachment not found"
    );
    assert!(TestDir::names_in(&dir.path().join("ENG-1")).is_empty());
}

#[test]
fn test_a_folder_that_cannot_be_written_is_reported() {
    let dir = TestDir::new("download-blocked");
    // A file where the issue folder would go.
    std::fs::write(dir.path().join("ENG-1"), "in the way").unwrap();
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .reply(200, named("a.txt", Some(1)));
    let message = err(download(&fake, dir.path()));
    assert!(
        message.starts_with(&format!(
            "Couldn't create the download folder {}",
            dir.path().join("ENG-1").display()
        )),
        "{message}"
    );
    assert_eq!(
        std::fs::read(dir.path().join("ENG-1")).unwrap(),
        b"in the way"
    );
}

#[test]
fn test_without_download_dir_the_default_under_home_is_used() {
    // A 0.1 config: no download_dir. The default goes under a test home.
    let home = TestDir::new("download-home");
    let fake = FakeJira::new();
    script(&fake, "a.txt", b"abc");
    let tool = AttachmentTool {
        download_limit: MAX_DOWNLOAD,
        home: Some(home.path().to_path_buf()),
    };
    let context = AppContext::ready(config(), fake.client());
    assert!(config().download_dir.is_none());
    let reply = ok(tool.call(
        json!({"key": "ENG-1", "action": "download", "id": "10001"}),
        &context,
        &Scripted::unable(),
    ));
    let path = home.path().join("Downloads/sovran_jira/ENG-1/a.txt");
    assert!(reply.ends_with(&path.display().to_string()), "{reply}");
    assert_eq!(std::fs::read(path).unwrap(), b"abc");
}

#[test]
fn test_a_relative_download_dir_is_refused_before_downloading() {
    let fake = FakeJira::new();
    fake.on(Method::Get, ISSUE)
        .reply(200, named("a.txt", Some(1)));
    let config = crate::config::Config {
        download_dir: Some("Downloads".into()),
        ..config()
    };
    let message = err(AttachmentTool::default().call(
        json!({"key": "ENG-1", "action": "download", "id": "10001"}),
        &AppContext::ready(config, fake.client()),
        &Scripted::unable(),
    ));
    assert!(message.contains("isn't an absolute path"), "{message}");
    assert_eq!(fake.requests(), [list_request()]);
}

#[test]
fn test_the_issue_folder_uses_the_key_jira_returns() {
    let dir = TestDir::new("download-numeric");
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/10")
        .reply(200, named("a.txt", Some(1)));
    fake.on(Method::Get, CONTENT)
        .respond(Response::new(200, b"x".to_vec()));
    ok(run(
        &fake,
        dir.path(),
        json!({"key": "10", "action": "download", "id": "10001"}),
        &Scripted::unable(),
    ));
    assert!(dir.path().join("ENG-1/a.txt").exists());
}
