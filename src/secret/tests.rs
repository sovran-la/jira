use super::*;
use crate::config::test_dir::TestDir;
use std::path::Path;

const TOKEN: &str = "ATATT3xFfGF0-example-token";

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
fn chmod(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn test_round_trip() {
    let dir = TestDir::new("secret-round-trip");
    let paths = dir.paths();
    write(&paths, TOKEN).unwrap();
    assert_eq!(read(&paths).unwrap().as_deref(), Some(TOKEN));
}

#[test]
fn test_missing_is_none() {
    let dir = TestDir::new("secret-missing");
    assert!(read(&dir.paths()).unwrap().is_none());
}

#[test]
fn test_write_trims_and_read_trims_a_trailing_newline() {
    let dir = TestDir::new("secret-trim");
    let paths = dir.paths();
    write(&paths, &format!("  {TOKEN}\n")).unwrap();
    assert_eq!(std::fs::read_to_string(paths.token_file()).unwrap(), TOKEN);
    #[cfg(unix)]
    {
        // Rewritten by hand with an editor's newline, still 0600.
        std::fs::write(paths.token_file(), format!("{TOKEN}\n")).unwrap();
        chmod(&paths.token_file(), 0o600);
    }
    #[cfg(not(unix))]
    std::fs::write(paths.token_file(), format!("{TOKEN}\n")).unwrap();
    assert_eq!(read(&paths).unwrap().as_deref(), Some(TOKEN));
}

#[test]
fn test_empty_token_is_refused_on_write() {
    let dir = TestDir::new("secret-empty-write");
    let paths = dir.paths();
    let err = write(&paths, " \n").unwrap_err();
    assert!(matches!(err, SecretError::Empty { .. }), "{err:?}");
    assert!(!paths.token_file().exists());
}

#[cfg(unix)]
#[test]
fn test_empty_file_is_refused_on_read() {
    let dir = TestDir::new("secret-empty-read");
    let paths = dir.paths();
    write(&paths, TOKEN).unwrap();
    std::fs::write(paths.token_file(), "\n").unwrap();
    let err = read(&paths).unwrap_err();
    assert!(matches!(err, SecretError::Empty { .. }), "{err:?}");
    assert!(err.to_string().contains("sovran_jira install"), "{err}");
}

#[cfg(unix)]
#[test]
fn test_write_makes_the_file_0600_and_the_dir_0700() {
    let dir = TestDir::new("secret-modes");
    let paths = dir.paths();
    write(&paths, TOKEN).unwrap();
    assert_eq!(mode_of(&paths.token_file()), 0o600);
    assert_eq!(mode_of(paths.dir()), 0o700);
}

#[cfg(unix)]
#[test]
fn test_write_tightens_an_existing_loose_dir() {
    // Decision: the state directory is ours and holds the token, so a loose
    // mode (someone's `mkdir -p ~/.sovran/jira` under umask 022) is fixed.
    let dir = TestDir::new("secret-loose-dir");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.dir()).unwrap();
    chmod(paths.dir(), 0o755);
    write(&paths, TOKEN).unwrap();
    assert_eq!(mode_of(paths.dir()), 0o700);
    // Only the state directory itself; its existing parent is left alone.
    chmod(dir.path(), 0o755);
    write(&paths, TOKEN).unwrap();
    assert_eq!(mode_of(dir.path()), 0o755);
}

#[cfg(unix)]
#[test]
fn test_write_replaces_a_loose_existing_file_with_a_0600_one() {
    let dir = TestDir::new("secret-replace-loose");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.dir()).unwrap();
    std::fs::write(paths.token_file(), "old").unwrap();
    chmod(&paths.token_file(), 0o644);
    write(&paths, TOKEN).unwrap();
    assert_eq!(mode_of(&paths.token_file()), 0o600);
    assert_eq!(read(&paths).unwrap().as_deref(), Some(TOKEN));
}

#[test]
fn test_overwrite_leaves_only_the_token_file() {
    let dir = TestDir::new("secret-overwrite");
    let paths = dir.paths();
    write(&paths, "first").unwrap();
    write(&paths, TOKEN).unwrap();
    assert_eq!(read(&paths).unwrap().as_deref(), Some(TOKEN));
    assert_eq!(TestDir::names_in(paths.dir()), vec!["token"]);
}

#[test]
fn test_failed_write_leaves_no_temp_file() {
    let dir = TestDir::new("secret-failed-write");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.token_file()).unwrap(); // rename onto a dir fails
    assert!(matches!(write(&paths, TOKEN), Err(SecretError::Io { .. })));
    assert_eq!(TestDir::names_in(paths.dir()), vec!["token"]);
}

#[cfg(unix)]
#[test]
fn test_read_refuses_group_or_world_access() {
    for mode in [
        0o640, 0o604, 0o644, 0o660, 0o606, 0o620, 0o602, 0o610, 0o601, 0o777,
    ] {
        let dir = TestDir::new("secret-loose");
        let paths = dir.paths();
        write(&paths, TOKEN).unwrap();
        chmod(&paths.token_file(), mode);
        let err = read(&paths).unwrap_err();
        let SecretError::TooOpen { path, mode: seen } = &err else {
            panic!("{mode:o}: expected TooOpen, got {err:?}");
        };
        assert_eq!(*seen, mode);
        assert_eq!(path, &paths.token_file());
        let text = err.to_string();
        let shown = paths.token_file().display().to_string();
        assert!(text.contains(&format!("chmod 600 {shown}")), "{text}");
        assert!(text.contains(&format!("{mode:04o}")), "{text}");
        assert!(
            !text.contains(TOKEN),
            "the token must never be in a message"
        );
    }
}

#[cfg(unix)]
#[test]
fn test_read_accepts_owner_only_modes() {
    for mode in [0o600, 0o400] {
        let dir = TestDir::new("secret-tight");
        let paths = dir.paths();
        write(&paths, TOKEN).unwrap();
        chmod(&paths.token_file(), mode);
        assert_eq!(read(&paths).unwrap().as_deref(), Some(TOKEN), "{mode:o}");
    }
}

#[cfg(unix)]
#[test]
fn test_unreadable_file_is_an_io_error() {
    let dir = TestDir::new("secret-unreadable");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.token_file()).unwrap(); // a directory, not a file
    chmod(&paths.token_file(), 0o700); // past the mode check, so the read fails
    let err = read(&paths).unwrap_err();
    assert!(matches!(err, SecretError::Io { .. }), "{err:?}");
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn test_delete_is_idempotent() {
    let dir = TestDir::new("secret-delete");
    let paths = dir.paths();
    write(&paths, TOKEN).unwrap();
    delete(&paths).unwrap();
    assert!(!paths.token_file().exists());
    delete(&paths).unwrap();
    assert!(read(&paths).unwrap().is_none());
}

#[test]
fn test_delete_in_a_missing_directory_is_fine() {
    let dir = TestDir::new("secret-delete-nodir");
    delete(&dir.paths()).unwrap();
}

#[test]
fn test_token_and_config_share_the_directory() {
    let dir = TestDir::new("secret-shared-dir");
    let paths = dir.paths();
    write(&paths, TOKEN).unwrap();
    let config = crate::config::Config {
        site: "https://acme.atlassian.net".into(),
        email: "you@acme.com".into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into()],
        download_dir: None,
    };
    config.save(&paths).unwrap();
    assert_eq!(TestDir::names_in(paths.dir()), vec!["config.toml", "token"]);
    let saved = std::fs::read_to_string(paths.config_file()).unwrap();
    assert!(!saved.contains(TOKEN));
}
