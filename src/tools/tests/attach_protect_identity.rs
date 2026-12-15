//! `jira_attach` refuses a file that is the config directory's, or one of
//! its entries', by device and inode, whatever its path says: the macOS
//! firmlink form, an entry that links out of the directory (alone, through
//! a chain, or a directory), and a hard link. Siblings are still read, and
//! entries that lead nowhere don't get in the way. Every directory here is a
//! [`TestDir`].
#![cfg(unix)]

use super::attach_protect::{refused, setup};
use crate::tools::attach::read_file;
use crate::tools::protect::{refusal, same_as};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

/// Moves `config/name` to `<root>/dotfiles/<name>` and links it back.
/// Returns where it went.
fn link_out(root: &Path, config: &Path, name: &str) -> PathBuf {
    let away = root.join("dotfiles").join(name);
    std::fs::create_dir_all(away.parent().unwrap()).unwrap();
    std::fs::rename(config.join(name), &away).unwrap();
    symlink(&away, config.join(name)).unwrap();
    away
}

#[track_caller]
fn read(path: &Path, protected: &[&Path]) -> Vec<u8> {
    let (resolved, bytes) = read_file(path, protected).unwrap();
    assert_eq!(resolved, std::fs::canonicalize(path).unwrap());
    bytes
}

#[cfg(target_os = "macos")]
#[test]
fn test_the_data_volume_firmlink_form_is_refused_on_macos() {
    let s = setup("protect-firmlink");
    let data = Path::new("/System/Volumes/Data");
    let alias = |path: &Path| data.join(path.strip_prefix("/").unwrap());
    if !alias(&s.config).exists() {
        eprintln!("skipping: {} has no firmlink form here", s.config.display());
        return;
    }
    for path in [
        s.config.join("token"),
        s.config.join("nested/deep.txt"),
        s.config.clone(),
    ] {
        let path = alias(&path);
        // `canonicalize` keeps the firmlink, so only the identity matches.
        let resolved = std::fs::canonicalize(&path).unwrap();
        assert!(!resolved.starts_with(&s.config), "{}", resolved.display());
        assert_eq!(refused(&path, &[&s.config]), refusal(&resolved, &s.config));
    }
    // A sibling in the same form is still read.
    let sibling = s.root.join("home/.sovran/jira-other.txt");
    std::fs::write(&sibling, "fine").unwrap();
    assert_eq!(read(&alias(&sibling), &[&s.config]), b"fine");
}

#[test]
fn test_a_token_linked_out_of_the_config_dir_is_refused_by_either_path() {
    let s = setup("protect-token-out");
    let away = link_out(&s.root, &s.config, "token");
    let entry = s.config.join("token");
    let expected = same_as(&away, &entry, &s.config);
    assert_eq!(refused(&entry, &[&s.config]), expected);
    assert_eq!(refused(&away, &[&s.config]), expected);
    // What else is in that folder is not the token, and is read.
    std::fs::write(s.root.join("dotfiles/other.txt"), "other").unwrap();
    assert_eq!(
        read(&s.root.join("dotfiles/other.txt"), &[&s.config]),
        b"other"
    );
}

#[test]
fn test_a_linked_out_token_is_refused_through_chains_on_both_sides() {
    let s = setup("protect-token-chain");
    // The entry is a chain: config/token -> mid -> dotfiles/token.
    let away = s.root.join("dotfiles/token");
    std::fs::create_dir_all(away.parent().unwrap()).unwrap();
    std::fs::rename(s.config.join("token"), &away).unwrap();
    let mid = s.root.join("mid-link");
    symlink(&away, &mid).unwrap();
    let entry = s.config.join("token");
    symlink(&mid, &entry).unwrap();
    // And the path asked for is a chain to the entry.
    let first = s.root.join("x.txt");
    symlink(&entry, &first).unwrap();
    let second = s.root.join("y.txt");
    symlink(&first, &second).unwrap();
    let expected = same_as(&away, &entry, &s.config);
    for path in [&entry, &mid, &first, &second, &away] {
        assert_eq!(refused(path, &[&s.config]), expected, "{}", path.display());
    }
}

#[test]
fn test_a_config_toml_linked_out_is_refused() {
    let s = setup("protect-config-out");
    let away = link_out(&s.root, &s.config, "config.toml");
    let entry = s.config.join("config.toml");
    let expected = same_as(&away, &entry, &s.config);
    assert_eq!(refused(&entry, &[&s.config]), expected);
    assert_eq!(refused(&away, &[&s.config]), expected);
}

#[test]
fn test_a_hard_link_to_the_token_outside_is_refused() {
    let s = setup("protect-hard-link");
    let entry = s.config.join("token");
    let copy = s.root.join("innocent.txt");
    std::fs::hard_link(&entry, &copy).unwrap();
    assert_eq!(
        refused(&copy, &[&s.config]),
        same_as(&copy, &entry, &s.config)
    );
    // A link to the hard link is the same file again.
    let link = s.root.join("link.txt");
    symlink(&copy, &link).unwrap();
    assert_eq!(
        refused(&link, &[&s.config]),
        same_as(&copy, &entry, &s.config)
    );
}

#[test]
fn test_a_hard_link_to_a_linked_out_token_is_refused() {
    let s = setup("protect-hard-link-out");
    let away = link_out(&s.root, &s.config, "token");
    let copy = s.root.join("copy.txt");
    std::fs::hard_link(&away, &copy).unwrap();
    assert_eq!(
        refused(&copy, &[&s.config]),
        same_as(&copy, &s.config.join("token"), &s.config)
    );
}

#[test]
fn test_everything_under_a_directory_entry_linked_out_is_refused() {
    let s = setup("protect-dir-out");
    let store = s.root.join("store/certs");
    std::fs::create_dir_all(store.join("deeper")).unwrap();
    std::fs::write(store.join("a.pem"), "a").unwrap();
    std::fs::write(store.join("deeper/b.pem"), "b").unwrap();
    let entry = s.config.join("certs");
    symlink(&store, &entry).unwrap();
    for (path, real) in [
        (entry.join("a.pem"), store.join("a.pem")),
        (store.join("a.pem"), store.join("a.pem")),
        (store.join("deeper/b.pem"), store.join("deeper/b.pem")),
        (entry.clone(), store.clone()),
    ] {
        assert_eq!(
            refused(&path, &[&s.config]),
            same_as(&real, &entry, &s.config),
            "{}",
            path.display()
        );
    }
    // Its sibling directory is not under it.
    std::fs::write(s.root.join("store/notes.txt"), "notes").unwrap();
    assert_eq!(
        read(&s.root.join("store/notes.txt"), &[&s.config]),
        b"notes"
    );
}

#[test]
fn test_siblings_and_unrelated_files_are_still_read() {
    let s = setup("protect-identity-siblings");
    link_out(&s.root, &s.config, "token");
    let sovran = s.root.join("home/.sovran");
    for (name, body) in [
        ("jira-other/x.txt", "other"),
        ("jira2/x.txt", "two"),
        ("notes.txt", "parent"),
    ] {
        let path = sovran.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        assert_eq!(read(&path, &[&s.config]), body.as_bytes(), "{name}");
    }
    // A copy of the token is a different file: a documented limit.
    let copy = s.root.join("copy.txt");
    std::fs::copy(s.config.join("token"), &copy).unwrap();
    assert_eq!(read(&copy, &[&s.config]), b"s3cret\n");
}

#[test]
fn test_entries_that_lead_nowhere_dont_stop_other_uploads() {
    let s = setup("protect-dangling");
    symlink(s.root.join("nowhere"), s.config.join("dangling")).unwrap();
    symlink(s.config.join("loop"), s.config.join("loop")).unwrap();
    // A link into a directory this process can't search.
    let locked = s.root.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("x"), "x").unwrap();
    symlink(locked.join("x"), s.config.join("unreachable")).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let file = s.root.join("fine.txt");
    std::fs::write(&file, "fine").unwrap();
    let bytes = read(&file, &[&s.config]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(bytes, b"fine");
    // The token beside them is still refused.
    let token = s.config.join("token");
    assert_eq!(refused(&token, &[&s.config]), refusal(&token, &s.config));
    // And a dangling entry's target, once it exists, is protected.
    std::fs::write(s.root.join("nowhere"), "later").unwrap();
    assert_eq!(
        refused(&s.root.join("nowhere"), &[&s.config]),
        same_as(
            &s.root.join("nowhere"),
            &s.config.join("dangling"),
            &s.config
        )
    );
}

#[test]
fn test_an_entry_linking_to_a_parent_protects_all_under_it() {
    // Fail-safe: a link to a directory protects everything in it.
    let s = setup("protect-parent-entry");
    let entry = s.config.join("home");
    symlink(s.root.join("home"), &entry).unwrap();
    let file = s.root.join("home/notes.txt");
    std::fs::write(&file, "notes").unwrap();
    assert_eq!(
        refused(&file, &[&s.config]),
        same_as(&file, &entry, &s.config)
    );
    let outside = s.root.join("outside.txt");
    std::fs::write(&outside, "out").unwrap();
    assert_eq!(read(&outside, &[&s.config]), b"out");
}

#[test]
fn test_the_refusal_names_the_file_the_entry_and_the_directory() {
    let s = setup("protect-same-text");
    let away = link_out(&s.root, &s.config, "token");
    assert_eq!(
        refused(&s.config.join("token"), &[&s.config]),
        format!(
            "{} is {} (or inside it), reached by another path. That is in sovran_jira's \
             config directory ({}), which holds the Jira API token; files from there can't \
             be attached. Nothing was uploaded.",
            away.display(),
            s.config.join("token").display(),
            s.config.display()
        )
    );
}

#[test]
fn test_the_identity_refusal_comes_before_the_open() {
    let s = setup("protect-identity-order");
    let away = link_out(&s.root, &s.config, "token");
    std::fs::set_permissions(&away, std::fs::Permissions::from_mode(0o000)).unwrap();
    let message = refused(&s.config.join("token"), &[&s.config]);
    std::fs::set_permissions(&away, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(message, same_as(&away, &s.config.join("token"), &s.config));
}
