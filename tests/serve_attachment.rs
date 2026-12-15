//! `jira_attach` and `jira_attachment` through the real binary and HTTP
//! client: an upload, and a download with a 0.1 config (no `download_dir`)
//! landing in the default folder under the test's `HOME`.

mod common;

use common::session::{STARTUP, assert_startup, call, initialize, set_up};
use common::stub::Stub;
use common::{Serve, TempHome};
use serde_json::json;

#[cfg(unix)]
#[test]
fn test_a_download_with_a_0_1_config_goes_to_the_default_folder() {
    let stub = Stub::replies(&[
        STARTUP,
        (
            "200 OK",
            r#"{"key": "ENG-1", "fields": {"attachment": [
                {"id": "10001", "filename": "notes.txt", "size": 11}]}}"#,
        ),
        ("200 OK", "hello world"),
    ]);
    let home = TempHome::new("serve-download");
    set_up(&home, &stub.url);
    let mut serve = Serve::start(&home.0);
    initialize(&mut serve, json!({}));
    let text = call(
        &mut serve,
        2,
        "jira_attachment",
        json!({"key": "ENG-1", "action": "download", "id": "10001"}),
    );
    let path = home.0.join("Downloads/sovran_jira/ENG-1/notes.txt");
    assert_eq!(
        text,
        format!(
            "Downloaded notes.txt (11 bytes) from ENG-1 to {}",
            path.display()
        )
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"hello world");
    serve.hang_up();
    assert!(serve.wait().success());
    assert_startup(&stub);
    assert_eq!(
        stub.seen().request_line,
        "GET /rest/api/3/issue/ENG-1?fields=attachment HTTP/1.1"
    );
    assert_eq!(
        stub.seen().request_line,
        "GET /rest/api/3/attachment/content/10001 HTTP/1.1"
    );
}

#[cfg(unix)]
#[test]
fn test_an_upload_names_the_resolved_file() {
    let stub = Stub::replies(&[
        STARTUP,
        (
            "200 OK",
            r#"[{"id": "10002", "filename": "upload.txt", "size": 5}]"#,
        ),
    ]);
    let home = TempHome::new("serve-upload");
    set_up(&home, &stub.url);
    let file = std::fs::canonicalize(&home.0).unwrap().join("upload.txt");
    std::fs::write(&file, "12345").unwrap();
    let mut serve = Serve::start(&home.0);
    initialize(&mut serve, json!({}));
    let text = call(
        &mut serve,
        2,
        "jira_attach",
        json!({"key": "ENG-1", "path": file.to_str().unwrap()}),
    );
    assert_eq!(
        text,
        format!(
            "Attached {} to ENG-1: upload.txt (5 bytes, ID 10002).",
            file.display()
        )
    );
    serve.hang_up();
    assert!(serve.wait().success());
    assert_startup(&stub);
    assert_eq!(
        stub.seen().request_line,
        "POST /rest/api/3/issue/ENG-1/attachments HTTP/1.1"
    );
}
