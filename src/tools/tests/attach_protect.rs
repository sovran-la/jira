//! `jira_attach` never reads a file from sovran_jira's config directory:
//! the files in it, the directory itself, in any case the volume ignores,
//! and before the file is opened or its size looked at. Siblings that only
//! share a prefix are still read. Paths through `..` and symlinks are in
//! `attach_protect_links`. Every directory here is a [`TestDir`]; nothing
//! touches the real home.
#![cfg(unix)]

use crate::config::test_dir::TestDir;
use crate::tools::Failure;
use crate::tools::attach::{MAX_UPLOAD, read_file};
use crate::tools::protect::{inside, refusal};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// A temp root (canonical) with a config directory at
/// `home/.sovran/jira` holding a token, a config and a nested file.
pub(super) struct Setup {
    _dir: TestDir,
    pub(super) root: PathBuf,
    pub(super) config: PathBuf,
}

pub(super) fn setup(label: &str) -> Setup {
    let dir = TestDir::new(label);
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let config = root.join("home/.sovran/jira");
    std::fs::create_dir_all(config.join("nested")).unwrap();
    std::fs::write(config.join("token"), "s3cret\n").unwrap();
    std::fs::write(config.join("config.toml"), "site = \"x\"\n").unwrap();
    std::fs::write(config.join("nested/deep.txt"), "deep").unwrap();
    Setup {
        _dir: dir,
        root,
        config,
    }
}

/// `read_file`'s refusal of `path` with `protected`.
#[track_caller]
pub(super) fn refused(path: &Path, protected: &[&Path]) -> String {
    match read_file(path, protected) {
        Err(Failure::Message(message)) => message,
        Ok((resolved, _)) => panic!("{} was read as {}", path.display(), resolved.display()),
        Err(other) => panic!("unexpected failure: {other:?}"),
    }
}

#[test]
fn test_files_directly_in_the_config_dir_are_refused() {
    let s = setup("protect-direct");
    for name in ["token", "config.toml", "nested/deep.txt"] {
        let path = s.config.join(name);
        assert_eq!(
            refused(&path, &[&s.config]),
            refusal(&path, &s.config),
            "{name}"
        );
    }
}

#[test]
fn test_the_refusal_says_nothing_was_uploaded_and_why() {
    let s = setup("protect-text");
    let token = s.config.join("token");
    assert_eq!(
        refused(&token, &[&s.config]),
        format!(
            "{} is in sovran_jira's config directory ({}), which holds the Jira API token; \
             files from there can't be attached. Nothing was uploaded.",
            token.display(),
            s.config.display()
        )
    );
}

#[test]
fn test_the_config_dir_itself_is_refused_as_the_config_dir() {
    let s = setup("protect-itself");
    assert_eq!(
        refused(&s.config, &[&s.config]),
        refusal(&s.config, &s.config)
    );
    let nested = s.config.join("nested");
    assert_eq!(refused(&nested, &[&s.config]), refusal(&nested, &s.config));
}

#[test]
fn test_siblings_that_share_a_prefix_are_read() {
    let s = setup("protect-siblings");
    let sovran = s.root.join("home/.sovran");
    for (name, body) in [
        ("jira-other/x.txt", "other"),
        ("jira2/x.txt", "two"),
        ("jira /x.txt", "space"),
        ("jira.bak", "backup"),
        ("jirax", "suffix"),
        ("notes.txt", "parent"),
    ] {
        let path = sovran.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        let (resolved, bytes) = read_file(&path, &[&s.config]).unwrap();
        assert_eq!(resolved, path, "{name}");
        assert_eq!(bytes, body.as_bytes(), "{name}");
    }
}

#[test]
fn test_a_missing_path_is_refused_without_reading_inside_or_out() {
    let s = setup("protect-missing");
    for path in [
        s.config.join("missing"),
        s.config.join("nested/missing/deeper"),
        s.root.join("missing.txt"),
    ] {
        let message = refused(&path, &[&s.config]);
        assert!(
            message.starts_with(&format!("Can't use {}: ", path.display())),
            "{message}"
        );
    }
}

#[test]
fn test_the_check_comes_before_the_open_and_the_size_check() {
    let s = setup("protect-order");
    // Unreadable: an open would fail with "Can't read".
    let locked = s.config.join("locked");
    std::fs::write(&locked, "s3cret").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(refused(&locked, &[&s.config]), refusal(&locked, &s.config));
    // Too big: the size check would name the size.
    let huge = s.config.join("huge");
    std::fs::File::create(&huge)
        .unwrap()
        .set_len(MAX_UPLOAD + 1)
        .unwrap();
    assert_eq!(refused(&huge, &[&s.config]), refusal(&huge, &s.config));
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn test_a_different_case_is_the_same_file_on_a_case_insensitive_volume() {
    let s = setup("protect-case");
    let variant = s.root.join("home/.Sovran/JIRA/Token");
    let token = s.config.join("token");
    if variant.exists() {
        // canonicalize returns the case on disk, so this is the token.
        assert_eq!(refused(&variant, &[&s.config]), refusal(&token, &s.config));
        // And a config dir configured in another case still protects it.
        let configured = s.root.join("HOME/.SOVRAN/Jira");
        assert_eq!(
            refused(&token, &[&configured]),
            refusal(&token, &configured)
        );
    } else {
        // Case-sensitive: there is no such file to read.
        let message = refused(&variant, &[&s.config]);
        assert!(message.starts_with("Can't use "), "{message}");
    }
}

#[test]
fn test_every_protected_dir_is_checked_and_none_means_no_check() {
    let s = setup("protect-several");
    let other = s.root.join("other-secrets");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("key"), "k").unwrap();
    let key = other.join("key");
    assert_eq!(refused(&key, &[&s.config, &other]), refusal(&key, &other));
    let token = s.config.join("token");
    assert_eq!(
        refused(&token, &[&other, &s.config]),
        refusal(&token, &s.config)
    );
    let (_, bytes) = read_file(&token, &[]).unwrap();
    assert_eq!(bytes, b"s3cret\n");
}

#[test]
fn test_inside_compares_whole_components() {
    let s = setup("protect-inside");
    assert!(inside(&s.config, &s.config));
    assert!(inside(&s.config.join("token"), &s.config));
    assert!(!inside(
        &s.root.join("home/.sovran/jira-other/x"),
        &s.config
    ));
    assert!(!inside(&s.root.join("home/.sovran/jira2"), &s.config));
    assert!(!inside(&s.root.join("home/.sovran"), &s.config));
    assert!(!inside(&s.root, &s.config));
}

#[test]
fn test_a_config_dir_that_cant_be_resolved_is_compared_as_given() {
    let s = setup("protect-unresolved");
    let gone = s.root.join("not-there/jira");
    assert!(inside(&gone.join("token"), &gone));
    assert!(inside(&gone, &gone));
    assert!(!inside(&s.root.join("not-there/jira-other/token"), &gone));
    assert!(!inside(&s.config.join("token"), &gone));
    let (_, bytes) = read_file(&s.config.join("token"), &[&gone]).unwrap();
    assert_eq!(bytes, b"s3cret\n");
}
