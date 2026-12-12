//! `missing_dirs` and `remove_empty_dirs`: undoing exactly what `ensure_dir`
//! created.

use super::*;
use crate::config::test_dir::TestDir;

#[test]
fn test_missing_dirs_lists_what_ensure_dir_creates_deepest_first() {
    let dir = TestDir::new("fs-missing");
    let root = dir.path().to_path_buf();
    let deep = root.join("a/b/c");
    assert_eq!(
        missing_dirs(&deep),
        [root.join("a/b/c"), root.join("a/b"), root.join("a")]
    );
    ensure_dir(&deep).unwrap();
    assert!(missing_dirs(&deep).is_empty());
}

#[test]
fn test_missing_dirs_stops_at_the_first_that_exists() {
    let dir = TestDir::new("fs-missing-partial");
    let root = dir.path().to_path_buf();
    std::fs::create_dir(root.join("a")).unwrap();
    assert_eq!(
        missing_dirs(&root.join("a/b/c")),
        [root.join("a/b/c"), root.join("a/b")]
    );
}

#[test]
fn test_missing_dirs_treats_a_file_as_existing() {
    let dir = TestDir::new("fs-missing-file");
    let root = dir.path().to_path_buf();
    std::fs::write(root.join("a"), "x").unwrap();
    assert_eq!(missing_dirs(&root.join("b")), [root.join("b")]);
    assert!(missing_dirs(&root.join("a")).is_empty());
    // Under a file nothing can be checked (ENOTDIR, not "not found"), so
    // nothing is listed, and nothing would ever be removed.
    assert!(missing_dirs(&root.join("a/b")).is_empty());
}

#[test]
fn test_missing_dirs_of_a_relative_path_stops_before_the_empty_ancestor() {
    let missing = missing_dirs(Path::new("sovran_jira-no-such-dir/x"));
    assert_eq!(
        missing,
        [
            PathBuf::from("sovran_jira-no-such-dir/x"),
            PathBuf::from("sovran_jira-no-such-dir")
        ]
    );
}

#[test]
fn test_remove_empty_dirs_undoes_ensure_dir() {
    let dir = TestDir::new("fs-remove-all");
    let root = dir.path().to_path_buf();
    let deep = root.join("a/b/c");
    let created = missing_dirs(&deep);
    ensure_dir(&deep).unwrap();
    remove_empty_dirs(&created);
    assert!(TestDir::names_in(&root).is_empty());
}

#[test]
fn test_remove_empty_dirs_leaves_one_with_something_in_it_and_its_parents() {
    let dir = TestDir::new("fs-remove-some");
    let root = dir.path().to_path_buf();
    let deep = root.join("a/b/c");
    let created = missing_dirs(&deep);
    ensure_dir(&deep).unwrap();
    std::fs::write(root.join("a/b/kept"), "x").unwrap();
    remove_empty_dirs(&created);
    assert!(!deep.exists(), "the empty one went");
    assert_eq!(TestDir::names_in(&root.join("a/b")), ["kept"]);
    assert_eq!(TestDir::names_in(&root), ["a"]);
}

#[test]
fn test_remove_empty_dirs_leaves_files_and_ignores_what_is_gone() {
    let dir = TestDir::new("fs-remove-file");
    let root = dir.path().to_path_buf();
    std::fs::write(root.join("file"), "x").unwrap();
    remove_empty_dirs(&[root.join("file"), root.join("gone")]);
    assert_eq!(TestDir::names_in(&root), ["file"]);
}
