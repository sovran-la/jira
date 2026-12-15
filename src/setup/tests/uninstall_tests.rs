use super::*;
use crate::config::test_dir::TestDir;
use crate::secret;
use crate::setup::cleanup;
use crate::setup::tests::walkthrough_tests::expected_config;

fn installed(dir: &TestDir) -> Paths {
    let paths = dir.paths();
    expected_config(&paths).save(&paths).unwrap();
    secret::write(&paths, TOKEN).unwrap();
    paths
}

/// Run cleanup; return what it printed and how much input it left unread.
fn run_cleanup(paths: &Paths, lines: &str, interactive: bool) -> (String, usize) {
    let mut input = Cursor::new(lines.as_bytes().to_vec());
    let mut out = Vec::new();
    cleanup(&mut input, &mut out, paths, interactive).unwrap();
    let unread = lines.len() - input.position() as usize;
    (String::from_utf8(out).unwrap(), unread)
}

#[test]
fn test_yes_deletes_the_config_and_the_token() {
    for answer in ["y\n", "Y\n", "yes\n", " YES \n"] {
        let dir = TestDir::new("uninstall-yes");
        let paths = installed(&dir);
        let (out, _) = run_cleanup(&paths, answer, true);
        assert!(!paths.config_file().exists(), "{answer:?}");
        assert!(!paths.token_file().exists(), "{answer:?}");
        assert!(!paths.dir().exists(), "the emptied directory goes too");
        assert!(
            out.contains("Delete the Jira config and saved API token in") && out.contains("[y/N] "),
            "{out}"
        );
        assert!(out.ends_with("Deleted them.\n"), "{out}");
        assert!(!out.contains(TOKEN), "{out}");
    }
}

#[test]
fn test_no_enter_or_anything_else_keeps_them_and_says_where() {
    for answer in ["n\n", "\n", "nope\n", ""] {
        let dir = TestDir::new("uninstall-no");
        let paths = installed(&dir);
        let (out, _) = run_cleanup(&paths, answer, true);
        assert!(paths.config_file().exists(), "{answer:?}");
        assert!(paths.token_file().exists(), "{answer:?}");
        let kept = format!("Kept them in {}.", paths.dir().display());
        assert!(out.contains(&kept), "{answer:?}: {out}");
    }
}

#[test]
fn test_only_a_token_left_is_still_offered() {
    let dir = TestDir::new("uninstall-tokenonly");
    let paths = dir.paths();
    secret::write(&paths, TOKEN).unwrap();
    let (out, _) = run_cleanup(&paths, "y\n", true);
    assert!(!paths.token_file().exists());
    assert!(out.contains("Deleted them."), "{out}");
}

#[test]
fn test_nothing_there_asks_nothing() {
    let dir = TestDir::new("uninstall-empty");
    let paths = dir.paths();
    let (out, unread) = run_cleanup(&paths, "y\n", true);
    assert_eq!(out, "");
    assert_eq!(unread, 2, "no prompt, so nothing read");
}

#[test]
fn test_not_a_terminal_asks_nothing_and_keeps_them() {
    let dir = TestDir::new("uninstall-pipe");
    let paths = installed(&dir);
    let (out, unread) = run_cleanup(&paths, "y\n", false);
    assert_eq!(unread, 2, "a piped yes must not delete anything");
    assert!(paths.config_file().exists());
    assert!(paths.token_file().exists());
    assert!(out.contains(&paths.dir().display().to_string()), "{out}");
    assert!(
        out.starts_with("Left the Jira config and API token in"),
        "{out}"
    );
}

#[test]
fn test_other_files_in_the_directory_are_left_alone() {
    let dir = TestDir::new("uninstall-others");
    let paths = installed(&dir);
    std::fs::write(paths.dir().join("notes.txt"), "mine").unwrap();
    run_cleanup(&paths, "y\n", true);
    assert!(!paths.config_file().exists());
    assert!(!paths.token_file().exists());
    assert_eq!(TestDir::names_in(paths.dir()), ["notes.txt"]);
}
