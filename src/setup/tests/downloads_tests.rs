//! The download folder step: its default, `~`, relative answers, a folder
//! that can't be created or written, reruns, and what a save leaves behind.

use super::walkthrough_tests::{default_dir, expected_config, script_happy};
use super::walkthrough_write_tests::installed;
use super::*;
use crate::config::{Config, test_dir::TestDir};
use crate::setup::downloads::{absolute, check};
use std::path::{Path, PathBuf};

/// Everything before the download prompt on a first install.
const BEFORE: &str = "acme\nyou@acme.com\n\nENG, OPS\n2\n";

fn first_install(dir: &TestDir, downloads: &str) -> (Walk, Paths) {
    let paths = dir.paths();
    let fake = FakeJira::new();
    script_happy(&fake);
    let lines = format!("{BEFORE}{downloads}\n");
    (walk(&fake, &paths, &lines, &[TOKEN], &[]), paths)
}

fn saved_dir(paths: &Paths) -> String {
    Config::load(paths)
        .unwrap()
        .unwrap()
        .download_dir
        .expect("a download_dir")
}

#[test]
fn test_enter_takes_the_default_which_is_created_on_save_and_stored_absolute() {
    let dir = TestDir::new("dl-default");
    let (walk, paths) = first_install(&dir, "\n");
    walk.result.unwrap();
    let expected = default_dir(&paths);
    assert!(
        walk.out.contains(&format!(
            "Where should downloaded attachments go? A folder [{}]: ",
            expected.display()
        )),
        "{}",
        walk.out
    );
    assert_eq!(saved_dir(&paths), expected.to_string_lossy());
    assert!(Path::new(&saved_dir(&paths)).is_absolute());
    assert!(expected.is_dir(), "created on save");
}

#[test]
fn test_a_tilde_path_expands_under_home() {
    let dir = TestDir::new("dl-tilde");
    let (walk, paths) = first_install(&dir, "~/Jira files/\n");
    walk.result.unwrap();
    let expected = home_for(&paths).join("Jira files");
    assert_eq!(saved_dir(&paths), expected.to_string_lossy());
    assert!(expected.is_dir());
}

#[test]
fn test_an_absolute_path_is_kept() {
    let dir = TestDir::new("dl-absolute");
    let target = dir.path().join("elsewhere").join("files");
    let (walk, paths) = first_install(&dir, &format!("{}\n", target.display()));
    walk.result.unwrap();
    assert_eq!(saved_dir(&paths), target.to_string_lossy());
    assert!(target.is_dir());
}

#[test]
fn test_a_relative_path_is_refused_and_asked_again() {
    let dir = TestDir::new("dl-relative");
    let (walk, paths) = first_install(&dir, "Downloads/jira\n\n");
    walk.result.unwrap();
    assert!(
        walk.out
            .contains("\"Downloads/jira\" isn't a full path. Give one starting with / or ~"),
        "{}",
        walk.out
    );
    assert_eq!(saved_dir(&paths), default_dir(&paths).to_string_lossy());
    assert!(!dir.path().join("Downloads").exists());
}

#[test]
fn test_a_folder_that_cannot_be_created_is_refused_and_asked_again() {
    let dir = TestDir::new("dl-uncreatable");
    let file = dir.path().join("a-file");
    std::fs::write(&file, "x").unwrap();
    let bad = file.join("sub");
    let good = dir.path().join("good");
    let (walk, paths) = first_install(&dir, &format!("{}\n\n{}\n", bad.display(), good.display()));
    walk.result.unwrap();
    assert!(
        walk.out
            .contains(&format!("Can't use {} for downloads: ", bad.display())),
        "{}",
        walk.out
    );
    assert!(walk.out.contains("Choose another folder."), "{}", walk.out);
    // After a failure nothing is offered, so the Enter asked again.
    let asked = "Where should downloaded attachments go? A folder: ";
    assert_eq!(walk.out.matches(asked).count(), 2, "{}", walk.out);
    assert_eq!(saved_dir(&paths), good.to_string_lossy());
}

#[cfg(unix)]
#[test]
fn test_a_folder_that_cannot_be_written_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TestDir::new("dl-readonly");
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();
    if std::fs::write(locked.join("probe"), "x").is_ok() {
        // Running as root: permissions don't stop writes, so nothing to test.
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
        return;
    }
    let good = dir.path().join("good");
    let (walk, paths) = first_install(&dir, &format!("{}\n{}\n", locked.display(), good.display()));
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    walk.result.unwrap();
    assert!(
        walk.out
            .contains(&format!("Can't use {} for downloads: ", locked.display())),
        "{}",
        walk.out
    );
    assert_eq!(saved_dir(&paths), good.to_string_lossy());
    assert_eq!(
        TestDir::names_in(&locked),
        Vec::<String>::new(),
        "no probe left behind"
    );
}

#[test]
fn test_a_rerun_offers_and_keeps_the_current_folder() {
    let dir = TestDir::new("dl-rerun");
    let paths = installed(&dir);
    let custom = dir.path().join("custom");
    let mut config = expected_config(&paths);
    config.download_dir = Some(custom.to_string_lossy().into_owned());
    config.save(&paths).unwrap();
    let before = std::fs::read(paths.config_file()).unwrap();
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, "\n\n\n\n\n\n\n", &[""], &[]);
    walk.result.unwrap();
    assert!(
        walk.out
            .contains(&format!("A folder [{}]: ", custom.display())),
        "{}",
        walk.out
    );
    assert_eq!(std::fs::read(paths.config_file()).unwrap(), before);
    assert!(custom.is_dir());
}

#[test]
fn test_a_rerun_over_a_0_1_config_adds_the_default_and_changes_nothing_else() {
    let dir = TestDir::new("dl-from-0.1");
    let paths = installed(&dir);
    let mut old = expected_config(&paths);
    old.download_dir = None;
    old.save(&paths).unwrap();
    let text = std::fs::read_to_string(paths.config_file()).unwrap();
    assert!(!text.contains("download_dir"), "{text}");
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, "\n\n\n\n\n\n\n", &[""], &[]);
    walk.result.unwrap();
    assert_eq!(Config::load(&paths).unwrap(), Some(expected_config(&paths)));
}

#[test]
fn test_end_of_input_at_the_prompt_writes_nothing() {
    let dir = TestDir::new("dl-eof");
    let paths = dir.paths();
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, BEFORE, &[TOKEN], &[]);
    assert!(is_eof(&walk.result.unwrap_err()));
    assert!(!paths.dir().exists());
    assert!(!home_for(&paths).exists());
}

#[test]
fn test_the_check_creates_nothing_that_stays() {
    let dir = TestDir::new("dl-check");
    let deep = dir.path().join("a").join("b").join("c");
    check(&deep).unwrap();
    assert!(!dir.path().join("a").exists());
    // An existing folder is left as it was, contents included.
    let existing = dir.path().join("existing");
    std::fs::create_dir(&existing).unwrap();
    std::fs::write(existing.join("keep.txt"), "x").unwrap();
    check(&existing).unwrap();
    assert_eq!(TestDir::names_in(&existing), ["keep.txt"]);
    // A file is not a folder.
    assert!(check(&existing.join("keep.txt")).is_err());
}

#[test]
fn test_absolute_paths() {
    let home = Path::new("/home/ada");
    for (answer, expected) in [
        ("~", Some("/home/ada")),
        ("~/", Some("/home/ada")),
        ("~/Downloads/jira", Some("/home/ada/Downloads/jira")),
        ("/data/./jira/../files/", Some("/data/files")),
        ("/", Some("/")),
        ("Downloads", None),
        ("./jira", None),
        ("~ada/jira", None),
        ("", None),
    ] {
        assert_eq!(
            absolute(answer, home),
            expected.map(PathBuf::from),
            "{answer:?}"
        );
    }
}

#[test]
fn test_a_failed_save_removes_the_download_folder_it_created() {
    let dir = TestDir::new("dl-save-fails");
    // The state directory can't be made: its parent is a file.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "x").unwrap();
    let paths = Paths::at(blocker.join("state"));
    let downloads = dir.path().join("new").join("downloads");
    let config = Config {
        download_dir: Some(downloads.to_string_lossy().into_owned()),
        ..expected_config(&dir.paths())
    };
    let result = crate::setup::save::save(&paths, &config, TOKEN);
    assert!(matches!(result, Err(Stop::Failed(_))), "{result:?}");
    assert!(
        !dir.path().join("new").exists(),
        "the created folders are gone"
    );
}

#[test]
fn test_a_download_folder_that_cannot_be_made_at_save_writes_nothing() {
    let dir = TestDir::new("dl-save-blocked");
    let paths = dir.paths();
    let file = dir.path().join("a-file");
    std::fs::write(&file, "x").unwrap();
    let config = Config {
        download_dir: Some(file.join("sub").to_string_lossy().into_owned()),
        ..expected_config(&paths)
    };
    let message = match crate::setup::save::save(&paths, &config, TOKEN) {
        Err(Stop::Failed(message)) => message,
        other => panic!("{other:?}"),
    };
    assert!(
        message.starts_with("Couldn't create the download folder "),
        "{message}"
    );
    assert!(!paths.dir().exists());
}
