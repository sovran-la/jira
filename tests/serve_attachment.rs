//! `jira_attach` and `jira_attachment` through the real binary and HTTP
//! client: an upload, a download with a 0.1 config (no `download_dir`)
//! landing in the default folder under the test's `HOME`, and the token
//! refused as an upload, through a link or when it is itself a link out of
//! the config directory, with nothing sent.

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

#[cfg(unix)]
#[test]
fn test_the_token_is_refused_through_a_link_and_jira_hears_nothing() {
    // The only reply after startup is an upload's; a refused call that sent
    // anything would take it, and the next upload would then fail.
    let stub = Stub::replies(&[
        STARTUP,
        (
            "200 OK",
            r#"[{"id": "10003", "filename": "fine.txt", "size": 4}]"#,
        ),
    ]);
    let home = TempHome::new("serve-upload-token");
    set_up(&home, &stub.url);
    let real_home = std::fs::canonicalize(&home.0).unwrap();
    let link = real_home.join("notes.txt");
    std::os::unix::fs::symlink(real_home.join(".sovran/jira/token"), &link).unwrap();
    let mut serve = Serve::start(&home.0);
    initialize(&mut serve, json!({}));
    let text = call(
        &mut serve,
        2,
        "jira_attach",
        json!({"key": "ENG-1", "path": link.to_str().unwrap()}),
    );
    assert_eq!(
        text,
        format!(
            "{} is in sovran_jira's config directory ({}), which holds the Jira API token; \
             files from there can't be attached. Nothing was uploaded.",
            real_home.join(".sovran/jira/token").display(),
            home.0.join(".sovran/jira").display()
        )
    );
    assert_startup(&stub);
    assert!(stub.try_seen().is_none());

    let fine = real_home.join("fine.txt");
    std::fs::write(&fine, "fine").unwrap();
    let text = call(
        &mut serve,
        3,
        "jira_attach",
        json!({"key": "ENG-1", "path": fine.to_str().unwrap()}),
    );
    assert!(text.starts_with("Attached "), "{text}");
    serve.hang_up();
    assert!(serve.wait().success());
    assert_eq!(
        stub.seen().request_line,
        "POST /rest/api/3/issue/ENG-1/attachments HTTP/1.1"
    );
}

#[cfg(unix)]
#[test]
fn test_a_token_linked_out_of_the_config_dir_is_refused_and_jira_hears_nothing() {
    // A token kept elsewhere (a dotfiles folder, say) and linked in: the
    // server reads it through the link, and refuses to upload it by either
    // path. Startup is the only exchange the stub expects.
    use std::os::unix::fs::PermissionsExt;
    let stub = Stub::replies(&[STARTUP]);
    let home = TempHome::new("serve-upload-token-out");
    set_up(&home, &stub.url);
    let real_home = std::fs::canonicalize(&home.0).unwrap();
    let away = real_home.join("dotfiles/jira-token");
    std::fs::create_dir_all(away.parent().unwrap()).unwrap();
    let entry = home.0.join(".sovran/jira/token");
    std::fs::rename(&entry, &away).unwrap();
    std::fs::set_permissions(&away, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&away, &entry).unwrap();
    let mut serve = Serve::start(&home.0);
    initialize(&mut serve, json!({}));
    let expected = format!(
        "{} is {} (or inside it), reached by another path. That is in sovran_jira's \
         config directory ({}), which holds the Jira API token; files from there can't be \
         attached. Nothing was uploaded.",
        away.display(),
        entry.display(),
        home.0.join(".sovran/jira").display()
    );
    for (id, path) in [(2, &entry), (3, &away)] {
        let text = call(
            &mut serve,
            id,
            "jira_attach",
            json!({"key": "ENG-1", "path": path.to_str().unwrap()}),
        );
        assert_eq!(text, expected);
    }
    serve.hang_up();
    assert!(serve.wait().success());
    assert_startup(&stub);
    assert!(stub.try_seen().is_none());
}
