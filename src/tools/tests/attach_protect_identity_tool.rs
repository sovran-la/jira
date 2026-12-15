//! The identity half of `jira_attach`'s config-directory refusal through
//! the tool and a context read from disk: a token linked out of the
//! directory, a hard link to it, and (on macOS) the firmlink form are
//! refused with nothing sent, while the file beside the linked-out token is
//! still uploaded. Every directory here is a [`TestDir`].
#![cfg(unix)]

use super::gate::from_dir;
use super::{config, err, ok};
use crate::config::test_dir::TestDir;
use crate::jira::fake::FakeJira;
use crate::jira::{FilePart, Method, Request};
use crate::secret;
use crate::server::AppContext;
use crate::tools::AttachTool;
use crate::tools::protect::same_as;
use serde_json::json;
use sml_mcps::CallToolResult;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

const UPLOAD: &str = "/rest/api/3/issue/ENG-1/attachments";

fn attach(context: &AppContext, path: &Path) -> CallToolResult {
    AttachTool.call(
        json!({"key": "ENG-1", "path": path.to_str().unwrap()}),
        context,
    )
}

/// `dir` set up the way `install` leaves it, then its token moved to
/// `<root>/dotfiles/jira-token` and linked back. Returns the canonical root
/// and where the token went.
fn installed_with_token_out(label: &str) -> (TestDir, PathBuf, PathBuf) {
    let dir = TestDir::new(label);
    config().save(&dir.paths()).unwrap();
    secret::write(&dir.paths(), "s3cret").unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let away = root.join("dotfiles/jira-token");
    std::fs::create_dir_all(away.parent().unwrap()).unwrap();
    let token = dir.paths().dir().join("token");
    std::fs::rename(&token, &away).unwrap();
    std::fs::set_permissions(&away, std::fs::Permissions::from_mode(0o600)).unwrap();
    symlink(&away, &token).unwrap();
    (dir, root, away)
}

#[test]
fn test_a_linked_out_token_is_refused_and_its_neighbour_uploaded() {
    let (dir, root, away) = installed_with_token_out("protect-tool-token-out");
    let fake = FakeJira::new();
    fake.on(Method::Post, UPLOAD).reply(
        200,
        json!([{"id": "10001", "filename": "notes.txt", "size": 5}]),
    );
    let (context, _) = from_dir(&dir, &fake);
    // The server still works with its token behind a link.
    assert!(context.session().is_ok());
    let entry = dir.paths().dir().join("token");
    let expected = same_as(&away, &entry, dir.paths().dir());
    let hard = root.join("hard.txt");
    std::fs::hard_link(&away, &hard).unwrap();
    for (path, expected) in [
        (&entry, expected.clone()),
        (&away, expected.clone()),
        (&hard, same_as(&hard, &entry, dir.paths().dir())),
    ] {
        assert_eq!(err(attach(&context, path)), expected, "{}", path.display());
    }
    assert_eq!(fake.requests(), Vec::<Request>::new());

    let notes = root.join("dotfiles/notes.txt");
    std::fs::write(&notes, "hello").unwrap();
    let reply = ok(attach(&context, &notes));
    assert!(reply.starts_with(&format!("Attached {} to ENG-1", notes.display())));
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
fn test_a_ready_context_protects_entries_linked_out_of_what_it_is_given() {
    let (dir, _, away) = installed_with_token_out("protect-tool-ready-out");
    let fake = FakeJira::new();
    let context = super::ready(&fake).protecting(dir.paths().dir());
    let entry = dir.paths().dir().join("token");
    assert_eq!(
        err(attach(&context, &away)),
        same_as(&away, &entry, dir.paths().dir())
    );
    assert_eq!(fake.requests(), Vec::<Request>::new());
}

#[cfg(target_os = "macos")]
#[test]
fn test_the_firmlink_form_of_the_token_is_refused_by_a_context_from_disk() {
    let dir = TestDir::new("protect-tool-firmlink");
    config().save(&dir.paths()).unwrap();
    secret::write(&dir.paths(), "s3cret").unwrap();
    let real = std::fs::canonicalize(dir.paths().dir().join("token")).unwrap();
    let alias = Path::new("/System/Volumes/Data").join(real.strip_prefix("/").unwrap());
    if !alias.exists() {
        eprintln!("skipping: {} has no firmlink form here", real.display());
        return;
    }
    let fake = FakeJira::new();
    let (context, _) = from_dir(&dir, &fake);
    let resolved = std::fs::canonicalize(&alias).unwrap();
    assert_eq!(
        err(attach(&context, &alias)),
        crate::tools::protect::refusal(&resolved, dir.paths().dir())
    );
    assert_eq!(fake.requests(), Vec::<Request>::new());
}
