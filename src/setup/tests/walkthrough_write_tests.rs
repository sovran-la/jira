//! What the walkthrough writes, and that every way of stopping writes nothing.

use super::walkthrough_tests::{HAPPY, expected_config, script_happy};
use super::*;
use crate::config::{Config, test_dir::TestDir};
use crate::secret;

/// The bytes of both files, `None` where absent.
fn files(paths: &Paths) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    (
        std::fs::read(paths.config_file()).ok(),
        std::fs::read(paths.token_file()).ok(),
    )
}

/// A previous install: the happy config and token on disk.
pub(super) fn installed(dir: &TestDir) -> Paths {
    let paths = dir.paths();
    expected_config(&paths).save(&paths).unwrap();
    secret::write(&paths, TOKEN).unwrap();
    paths
}

#[test]
fn test_declining_the_recap_writes_nothing() {
    let dir = TestDir::new("setup-decline");
    let paths = dir.paths();
    let fake = FakeJira::new();
    script_happy(&fake);
    let lines = HAPPY.strip_suffix("\n").unwrap().to_string() + "n\n";
    let walk = walk(&fake, &paths, &lines, &[TOKEN], &[]);
    assert!(
        matches!(walk.result, Err(Stop::Declined)),
        "{:?}",
        walk.result
    );
    assert!(!paths.dir().exists(), "nothing may be written");
    assert!(!home_for(&paths).exists(), "not even the download folder");
    assert!(
        Stop::Declined.to_string().contains("Nothing was changed"),
        "the user is told"
    );
}

#[test]
fn test_declining_on_rerun_leaves_both_files_as_they_were() {
    let dir = TestDir::new("setup-decline-rerun");
    let paths = installed(&dir);
    let before = files(&paths);
    let fake = FakeJira::new();
    script_happy(&fake);
    // A new site name, a new token and new projects, then no.
    let lines = format!("{SITE}\n\n\nENG, OPS\n1\n\nn\n");
    let walk = walk(&fake, &paths, &lines, &["a-new-token"], &[]);
    assert!(matches!(walk.result, Err(Stop::Declined)));
    assert_eq!(files(&paths), before);
}

#[test]
fn test_end_of_input_at_every_stage_writes_nothing() {
    // Each prefix of the happy script ends at a different prompt.
    let stages: [(&str, &str, &[&str]); 8] = [
        ("site", "", &[]),
        ("email", "acme\n", &[]),
        ("token", "acme\nyou@acme.com\n", &[]),
        ("confirm", "acme\nyou@acme.com\n", &[TOKEN]),
        ("projects", "acme\nyou@acme.com\n\n", &[TOKEN]),
        ("default", "acme\nyou@acme.com\n\nENG, OPS\n", &[TOKEN]),
        ("downloads", "acme\nyou@acme.com\n\nENG, OPS\n2\n", &[TOKEN]),
        ("recap", "acme\nyou@acme.com\n\nENG, OPS\n2\n\n", &[TOKEN]),
    ];
    for (stage, lines, tokens) in stages {
        let dir = TestDir::new("setup-eof");
        let paths = dir.paths();
        let fake = FakeJira::new();
        script_happy(&fake);
        let walk = walk(&fake, &paths, lines, tokens, &[]);
        match walk.result {
            Err(Stop::Eof) => {}
            other => panic!("{stage}: {other:?}"),
        }
        assert!(!paths.dir().exists(), "{stage}: nothing may be written");
        assert!(
            !home_for(&paths).exists(),
            "{stage}: no download folder either"
        );
        if stage == "site" {
            assert!(fake.requests().is_empty(), "no request before a site");
        }
    }
}

#[test]
fn test_end_of_input_on_rerun_leaves_both_files_as_they_were() {
    let dir = TestDir::new("setup-eof-rerun");
    let paths = installed(&dir);
    let before = files(&paths);
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, "\n\n", &[""], &[]);
    assert!(matches!(walk.result, Err(Stop::Eof)));
    assert_eq!(files(&paths), before);
}

#[test]
fn test_rerun_with_enter_everywhere_changes_nothing_and_still_verifies() {
    let dir = TestDir::new("setup-rerun");
    let paths = installed(&dir);
    let before = files(&paths);
    let fake = FakeJira::new();
    script_happy(&fake);
    // Site, email, token (hidden), confirm, projects, default, downloads,
    // recap.
    let walk = walk(&fake, &paths, "\n\n\n\n\n\n\n", &[""], &[]);
    walk.result.unwrap();
    assert_eq!(files(&paths), before, "same config and token");

    for shown in [
        format!("[{SITE}]: "),
        format!("[{EMAIL}]: "),
        "press Enter to keep the saved one".to_string(),
        "[ENG, OPS]: ".to_string(),
        "Default project [2]: ".to_string(),
    ] {
        assert!(
            walk.out.contains(&shown),
            "missing {shown:?}:\n{}",
            walk.out
        );
    }
    assert!(
        !walk.out.contains(TOKEN),
        "the token was printed:\n{}",
        walk.out
    );
    // The kept values were checked, the kept token signed in.
    fake.assert_done();
    assert_eq!(
        walk.connects[1].1,
        Some(Credentials {
            email: EMAIL.into(),
            token: TOKEN.into()
        })
    );
}

#[test]
fn test_rerun_changing_only_the_token_rewrites_only_the_token() {
    let dir = TestDir::new("setup-newtoken");
    let paths = installed(&dir);
    let (config_before, _) = files(&paths);
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, "\n\n\n\n\n\n\n", &["new-token-42"], &[]);
    walk.result.unwrap();
    assert_eq!(files(&paths).0, config_before);
    assert_eq!(
        secret::read(&paths).unwrap().as_deref(),
        Some("new-token-42")
    );
}

#[test]
fn test_rerun_changing_the_projects_rewrites_just_those() {
    let dir = TestDir::new("setup-newprojects");
    let paths = installed(&dir);
    let fake = FakeJira::new();
    cloud(&fake);
    myself(&fake, "Ada Lovelace", Some(EMAIL));
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, true);
    let walk = walk(&fake, &paths, "\n\n\nENG\n\n\n", &[""], &[]);
    walk.result.unwrap();
    let config = Config::load(&paths).unwrap().unwrap();
    assert_eq!(config.projects, ["ENG"]);
    assert_eq!(config.default_project, "ENG");
    assert_eq!((config.site.as_str(), config.email.as_str()), (SITE, EMAIL));
    assert_eq!(secret::read(&paths).unwrap().as_deref(), Some(TOKEN));
}

#[cfg(unix)]
#[test]
fn test_a_loose_saved_token_is_not_offered_and_gets_replaced_0600() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TestDir::new("setup-loose");
    let paths = installed(&dir);
    let loose = std::fs::Permissions::from_mode(0o644);
    std::fs::set_permissions(paths.token_file(), loose).unwrap();
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, "\n\n\n\n\n\n\n", &["fresh-token"], &[]);
    walk.result.unwrap();
    assert!(walk.out.contains("chmod 600"), "{}", walk.out);
    assert!(!walk.out.contains("keep the saved one"), "{}", walk.out);
    assert_eq!(
        secret::read(&paths).unwrap().as_deref(),
        Some("fresh-token")
    );
}

#[test]
fn test_an_unreadable_config_is_mentioned_and_replaced() {
    let dir = TestDir::new("setup-badconfig");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.dir()).unwrap();
    std::fs::write(paths.config_file(), "this is = = not toml").unwrap();
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, HAPPY, &[TOKEN], &[]);
    walk.result.unwrap();
    assert!(walk.out.contains("It will be replaced."), "{}", walk.out);
    assert!(
        !walk.out.contains(&format!("[{SITE}]")),
        "no defaults from it"
    );
    assert_eq!(Config::load(&paths).unwrap(), Some(expected_config(&paths)));
}

#[test]
fn test_a_failed_config_save_puts_the_old_token_back() {
    let dir = TestDir::new("setup-savefail");
    let paths = dir.paths();
    secret::write(&paths, TOKEN).unwrap();
    // A non-empty directory where config.toml goes: the rename onto it fails.
    std::fs::create_dir_all(paths.config_file().join("blocker")).unwrap();
    let fake = FakeJira::new();
    script_happy(&fake);
    // The blocked config can't be read either, so nothing is prefilled.
    let walk = walk(&fake, &paths, HAPPY, &["a-new-token"], &[]);
    let message = failed(walk.result);
    assert!(message.contains("Couldn't save the config"), "{message}");
    assert_eq!(secret::read(&paths).unwrap().as_deref(), Some(TOKEN));
}

#[test]
fn test_a_failed_config_save_on_a_first_install_leaves_no_token() {
    let dir = TestDir::new("setup-savefail-first");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.config_file().join("blocker")).unwrap();
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, HAPPY, &[TOKEN], &[]);
    failed(walk.result);
    assert!(!paths.token_file().exists());
}

#[test]
fn test_a_failed_token_save_writes_no_config() {
    let dir = TestDir::new("setup-tokenfail");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.token_file().join("blocker")).unwrap();
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, HAPPY, &[TOKEN], &[]);
    let message = failed(walk.result);
    assert!(message.contains("Couldn't save the API token"), "{message}");
    assert!(!paths.config_file().exists());
}
