//! `jira_attach` refuses a file in sovran_jira's config directory however
//! a path reaches it: through `..`, a symlink to the file, a symlink to the
//! directory or its parent, or a config directory that is itself a symlink
//! (or under one). Every directory here is a [`TestDir`].
#![cfg(unix)]

use super::attach_protect::{refused, setup};
use crate::config::test_dir::TestDir;
use crate::tools::protect::refusal;
use std::os::unix::fs::symlink;
#[test]
fn test_a_symlink_outside_pointing_in_is_refused() {
    let s = setup("protect-link-in");
    let link = s.root.join("innocent.txt");
    symlink(s.config.join("token"), &link).unwrap();
    let chain = s.root.join("chain.txt");
    symlink(&link, &chain).unwrap();
    let token = s.config.join("token");
    for path in [&link, &chain] {
        assert_eq!(refused(path, &[&s.config]), refusal(&token, &s.config));
    }
}

#[test]
fn test_dot_dot_traversal_into_the_config_dir_is_refused() {
    let s = setup("protect-dotdot");
    std::fs::create_dir_all(s.root.join("elsewhere/deeper")).unwrap();
    let token = s.config.join("token");
    for path in [
        s.root.join("elsewhere/../home/.sovran/jira/token"),
        s.root
            .join("elsewhere/deeper/../../home/./.sovran/jira/token"),
        s.config.join("nested/../token"),
    ] {
        assert_eq!(
            refused(&path, &[&s.config]),
            refusal(&token, &s.config),
            "{}",
            path.display()
        );
    }
}

#[test]
fn test_a_path_through_a_symlink_to_the_config_dir_is_refused() {
    let s = setup("protect-dir-link");
    let link = s.root.join("looks-harmless");
    symlink(&s.config, &link).unwrap();
    let parent_link = s.root.join("dot-sovran");
    symlink(s.root.join("home/.sovran"), &parent_link).unwrap();
    for (path, real) in [
        (link.join("token"), s.config.join("token")),
        (
            link.join("nested/deep.txt"),
            s.config.join("nested/deep.txt"),
        ),
        (link.clone(), s.config.clone()),
        (
            parent_link.join("jira/config.toml"),
            s.config.join("config.toml"),
        ),
    ] {
        assert_eq!(
            refused(&path, &[&s.config]),
            refusal(&real, &s.config),
            "{}",
            path.display()
        );
    }
}

#[test]
fn test_a_config_dir_that_is_a_symlink_protects_the_real_directory() {
    // `~/.sovran/jira` is a link to where the files really are: both the
    // real path and the path through the link are refused.
    let dir = TestDir::new("protect-linked-config");
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let real = root.join("store/jira-real");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("token"), "s3cret\n").unwrap();
    std::fs::create_dir_all(root.join("home/.sovran")).unwrap();
    let configured = root.join("home/.sovran/jira");
    symlink(&real, &configured).unwrap();
    let token = real.join("token");
    for path in [token.clone(), configured.join("token")] {
        assert_eq!(
            refused(&path, &[&configured]),
            refusal(&token, &configured),
            "{}",
            path.display()
        );
    }
}

#[test]
fn test_a_config_dir_under_a_symlinked_parent_protects_the_real_directory() {
    // `~/.sovran` is the link: the configured `~/.sovran/jira` is reached
    // through it, and the files' real path doesn't start with it.
    let dir = TestDir::new("protect-linked-parent");
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let real = root.join("elsewhere/sovran");
    std::fs::create_dir_all(real.join("jira")).unwrap();
    std::fs::write(real.join("jira/token"), "s3cret\n").unwrap();
    std::fs::create_dir_all(root.join("home")).unwrap();
    symlink(&real, root.join("home/.sovran")).unwrap();
    let configured = root.join("home/.sovran/jira");
    let token = real.join("jira/token");
    for path in [token.clone(), configured.join("token")] {
        assert_eq!(
            refused(&path, &[&configured]),
            refusal(&token, &configured),
            "{}",
            path.display()
        );
    }
}
