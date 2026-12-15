//! The save's rollback: a failed write leaves no directory the save created,
//! and none it didn't.

use super::*;
use crate::config::{Config, ConfigError, ensure_dir, test_dir::TestDir};
use crate::secret::{self, SecretError};
use crate::setup::save::{save, save_with};
use std::io;
use std::path::PathBuf;

/// A home directory that exists, and `Paths` at `<home>/.sovran/jira`, which
/// doesn't.
fn home(dir: &TestDir) -> (PathBuf, Paths) {
    let home = dir.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let paths = Paths::at(home.join(".sovran/jira"));
    (home, paths)
}

fn config() -> Config {
    Config {
        site: SITE.into(),
        email: EMAIL.into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into()],
        download_dir: None,
    }
}

fn disk_full() -> io::Error {
    io::Error::other("No space left on device")
}

/// The config write fails after the token write created both directories.
fn config_fails(paths: &Paths) -> Result<(), Stop> {
    save_with(
        paths,
        || secret::write(paths, TOKEN),
        || {
            Err(ConfigError::Io {
                path: paths.config_file(),
                source: disk_full(),
            })
        },
    )
}

/// The token write fails after creating both directories, writing nothing.
fn token_fails(paths: &Paths) -> Result<(), Stop> {
    save_with(
        paths,
        || {
            ensure_dir(paths.dir()).unwrap();
            Err(SecretError::Io {
                path: paths.token_file(),
                source: disk_full(),
            })
        },
        || panic!("the config is not written after the token failed"),
    )
}

#[test]
fn test_a_failed_first_config_save_leaves_no_sovran_dir() {
    let dir = TestDir::new("save-first-config");
    let (home, paths) = home(&dir);
    let message = failed(config_fails(&paths));
    assert!(
        message.starts_with("Couldn't save the config: "),
        "{message}"
    );
    assert!(message.contains("No space left on device"), "{message}");
    assert!(
        TestDir::names_in(&home).is_empty(),
        "{:?}",
        TestDir::names_in(&home)
    );
}

#[test]
fn test_a_failed_first_token_save_leaves_no_sovran_dir() {
    let dir = TestDir::new("save-first-token");
    let (home, paths) = home(&dir);
    let message = failed(token_fails(&paths));
    assert!(
        message.starts_with("Couldn't save the API token: "),
        "{message}"
    );
    assert!(
        TestDir::names_in(&home).is_empty(),
        "{:?}",
        TestDir::names_in(&home)
    );
}

#[test]
fn test_a_sovran_dir_that_was_already_there_is_kept() {
    for other in [None, Some("other-tool")] {
        let dir = TestDir::new("save-sovran-kept");
        let (home, paths) = home(&dir);
        let sovran = home.join(".sovran");
        std::fs::create_dir(&sovran).unwrap();
        if let Some(other) = other {
            std::fs::create_dir(sovran.join(other)).unwrap();
        }
        failed(config_fails(&paths));
        assert_eq!(TestDir::names_in(&home), [".sovran"], "{other:?}");
        let expected: Vec<&str> = other.into_iter().collect();
        assert_eq!(TestDir::names_in(&sovran), expected, "{other:?}");
    }
}

#[test]
fn test_a_state_dir_that_was_already_there_is_kept() {
    let dir = TestDir::new("save-state-kept");
    let (_, paths) = home(&dir);
    std::fs::create_dir_all(paths.dir()).unwrap();
    failed(config_fails(&paths));
    assert!(paths.dir().is_dir());
    assert!(TestDir::names_in(paths.dir()).is_empty());
}

#[test]
fn test_a_failed_rerun_puts_the_old_token_back_and_keeps_the_dirs() {
    let dir = TestDir::new("save-rerun");
    let (home, paths) = home(&dir);
    secret::write(&paths, "old-token").unwrap();
    let result = save_with(
        &paths,
        || secret::write(&paths, TOKEN),
        || {
            Err(ConfigError::Io {
                path: paths.config_file(),
                source: disk_full(),
            })
        },
    );
    failed(result);
    assert_eq!(secret::read(&paths).unwrap().as_deref(), Some("old-token"));
    assert_eq!(TestDir::names_in(&home), [".sovran"]);
    assert_eq!(TestDir::names_in(paths.dir()), ["token"]);
}

#[test]
fn test_a_successful_first_save_keeps_everything_it_created() {
    let dir = TestDir::new("save-ok");
    let (home, paths) = home(&dir);
    save(&paths, &config(), TOKEN).unwrap();
    assert_eq!(TestDir::names_in(&home), [".sovran"]);
    assert_eq!(TestDir::names_in(paths.dir()), ["config.toml", "token"]);
    assert_eq!(Config::load(&paths).unwrap(), Some(config()));
    assert_eq!(secret::read(&paths).unwrap().as_deref(), Some(TOKEN));
}
