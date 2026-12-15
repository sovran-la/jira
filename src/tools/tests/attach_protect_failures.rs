//! How the config-directory check behaves when the directory itself is
//! odd: missing (nothing to protect), a file, or there but impossible to
//! stat or list (every upload refused, saying why). Every directory here is
//! a [`TestDir`].
#![cfg(unix)]

use super::attach_protect::{refused, setup};
use crate::tools::attach::read_file;
use crate::tools::protect::{check, refusal};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Whether permissions bind this process (they don't for root).
fn permissions_apply(locked: &Path) -> bool {
    let applies = std::fs::read_dir(locked).is_err();
    if !applies {
        eprintln!("skipping: permissions don't apply to this user");
    }
    applies
}

#[track_caller]
fn assert_unchecked(message: &str, file: &Path, config: &Path) {
    let start = format!(
        "{} wasn't attached: sovran_jira's config directory ({}) holds the Jira API token, \
         and it can't be checked (",
        file.display(),
        config.display()
    );
    assert!(message.starts_with(&start), "{message}");
    assert!(
        message.ends_with("), so nothing can be attached until it can. Nothing was uploaded."),
        "{message}"
    );
}

#[test]
fn test_a_config_dir_that_cant_be_listed_refuses_every_upload() {
    let s = setup("protect-unlisted");
    let file = s.root.join("fine.txt");
    std::fs::write(&file, "fine").unwrap();
    chmod(&s.config, 0o300);
    if !permissions_apply(&s.config) {
        chmod(&s.config, 0o700);
        return;
    }
    let message = refused(&file, &[&s.config]);
    // A file inside is still refused as inside, without listing.
    let token = s.config.join("token");
    let inside = refused(&token, &[&s.config]);
    chmod(&s.config, 0o700);
    assert_unchecked(&message, &file, &s.config);
    assert_eq!(inside, refusal(&token, &s.config));
    // Once it can be listed again, the upload goes through.
    let (_, bytes) = read_file(&file, &[&s.config]).unwrap();
    assert_eq!(bytes, b"fine");
}

#[test]
fn test_a_config_dir_that_cant_be_stat_ed_refuses_every_upload() {
    let s = setup("protect-unstatable");
    let parent = s.root.join("home/.sovran");
    let file = s.root.join("fine.txt");
    std::fs::write(&file, "fine").unwrap();
    chmod(&parent, 0o000);
    if !permissions_apply(&parent) {
        chmod(&parent, 0o700);
        return;
    }
    let message = check(&file, &s.config);
    chmod(&parent, 0o700);
    assert_unchecked(&message.expect("refused"), &file, &s.config);
}

#[test]
fn test_a_missing_config_dir_protects_nothing_by_identity() {
    let s = setup("protect-gone");
    let file = s.root.join("fine.txt");
    std::fs::write(&file, "fine").unwrap();
    for gone in [
        s.root.join("not-there/jira"),
        s.root.join("fine.txt/jira"),
        s.root.join("dangling-dir"),
    ] {
        if gone.ends_with("dangling-dir") {
            symlink(s.root.join("nowhere"), &gone).unwrap();
        }
        assert_eq!(check(&file, &gone), None, "{}", gone.display());
    }
}

#[test]
fn test_a_config_dir_that_is_a_file_protects_that_file_only() {
    let s = setup("protect-file-dir");
    let odd = s.root.join("odd");
    std::fs::write(&odd, "odd").unwrap();
    assert_eq!(refused(&odd, &[&odd]), refusal(&odd, &odd));
    let link = s.root.join("odd-link");
    symlink(&odd, &link).unwrap();
    assert_eq!(refused(&link, &[&odd]), refusal(&odd, &odd));
    let file = s.root.join("fine.txt");
    std::fs::write(&file, "fine").unwrap();
    assert_eq!(check(&file, &odd), None);
}

#[test]
fn test_check_passes_files_unrelated_to_a_healthy_config_dir() {
    let s = setup("protect-healthy");
    for (name, body) in [("a.txt", "a"), ("home/b.txt", "b")] {
        let file = s.root.join(name);
        std::fs::write(&file, body).unwrap();
        assert_eq!(check(&file, &s.config), None, "{name}");
    }
    assert_eq!(check(&s.root, &s.config), None);
}
