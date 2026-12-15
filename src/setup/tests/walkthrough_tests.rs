//! The whole walkthrough: the happy path and the stops before the recap.

use super::*;
use crate::config::{Config, test_dir::TestDir};
use crate::jira::TransportError;

/// Everything a first install needs from Jira, in order.
pub(super) fn script_happy(fake: &FakeJira) {
    cloud(fake);
    myself(fake, "Ada Lovelace", Some(EMAIL));
    key(fake, "ENG", "Engineering");
    perms(fake, "ENG", true, true);
    key(fake, "OPS", "Operations");
    perms(fake, "OPS", true, true);
}

/// Site, email, confirm, projects, default, download folder, recap.
pub(super) const HAPPY: &str = "acme\nyou@acme.com\n\nENG, OPS\n2\n\n\n";

/// What [`HAPPY`] saves for a walkthrough over `paths`: the download folder
/// is the default under the test's own home (see [`home_for`]).
pub(super) fn expected_config(paths: &Paths) -> Config {
    Config {
        site: SITE.into(),
        email: EMAIL.into(),
        default_project: "OPS".into(),
        projects: vec!["ENG".into(), "OPS".into()],
        download_dir: Some(default_dir(paths).to_string_lossy().into_owned()),
    }
}

/// `<test home>/Downloads/sovran_jira`.
pub(super) fn default_dir(paths: &Paths) -> std::path::PathBuf {
    crate::config::default_download_dir(&home_for(paths))
}

#[cfg(unix)]
fn mode(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn test_a_first_install_saves_the_config_and_token() {
    let dir = TestDir::new("setup-happy");
    let paths = dir.paths();
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &paths, HAPPY, &[TOKEN], &["Claude Code", "Cursor"]);
    walk.result.unwrap();

    assert_eq!(Config::load(&paths).unwrap(), Some(expected_config(&paths)));
    assert_eq!(crate::secret::read(&paths).unwrap().as_deref(), Some(TOKEN));
    let config_text = std::fs::read_to_string(paths.config_file()).unwrap();
    assert!(!config_text.contains(TOKEN), "{config_text}");
    #[cfg(unix)]
    {
        assert_eq!(mode(&paths.token_file()), 0o600);
        assert_eq!(mode(&paths.config_file()), 0o600);
        assert_eq!(mode(paths.dir()), 0o700);
    }
    assert_eq!(TestDir::names_in(paths.dir()), ["config.toml", "token"]);

    assert!(
        !walk.out.contains(TOKEN),
        "the token was printed:\n{}",
        walk.out
    );
    assert_eq!(
        paths_sent(&fake),
        [
            "/rest/api/3/serverInfo",
            "/rest/api/3/myself",
            "/rest/api/3/project/search",
            "/rest/api/3/mypermissions",
            "/rest/api/3/project/search",
            "/rest/api/3/mypermissions",
        ]
    );
    let signed_in = Some(Credentials {
        email: EMAIL.into(),
        token: TOKEN.into(),
    });
    assert_eq!(
        walk.connects,
        [
            (SITE.to_string(), None),
            (SITE.to_string(), signed_in.clone()),
            (SITE.to_string(), signed_in),
        ],
        "serverInfo anonymous, everything after signed in"
    );
    fake.assert_done();
}

#[test]
fn test_the_recap_shows_everything_but_the_token() {
    let dir = TestDir::new("setup-recap");
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(
        &fake,
        &dir.paths(),
        HAPPY,
        &[TOKEN],
        &["Claude Code", "Cursor"],
    );
    walk.result.unwrap();
    let recap = format!(
        "Ready to save:\n\
        \x20 Site:          https://acme.atlassian.net\n\
        \x20 Signed in as:  Ada Lovelace (you@acme.com)\n\
        \x20 Projects:      ENG - Engineering\n\
        \x20                OPS - Operations (default)\n\
        \x20 Downloads:     {}\n\
        \x20 MCP clients:   Claude Code, Cursor\n\
        \n\
        Save this and add sovran_jira to those MCP clients? [Y/n] ",
        default_dir(&dir.paths()).display()
    );
    assert!(walk.out.contains(&recap), "{}", walk.out);
    assert!(walk.out.contains("Saved "), "{}", walk.out);
}

#[test]
fn test_the_recap_says_when_no_mcp_client_was_found() {
    let dir = TestDir::new("setup-noclients");
    let fake = FakeJira::new();
    script_happy(&fake);
    let walk = walk(&fake, &dir.paths(), HAPPY, &[TOKEN], &[]);
    walk.result.unwrap();
    assert!(
        walk.out
            .contains("  MCP clients:   none found on this machine\n\nSave this? [Y/n] "),
        "{}",
        walk.out
    );
}

/// A stop at the site leaves nothing behind and asks Jira nothing more.
fn assert_site_stop(fake: &FakeJira, expected: &str) {
    let dir = TestDir::new("setup-sitestop");
    let paths = dir.paths();
    let walk = walk(fake, &paths, HAPPY, &[TOKEN], &[]);
    let message = failed(walk.result);
    assert!(message.contains(expected), "{message}");
    assert_eq!(paths_sent(fake), ["/rest/api/3/serverInfo"]);
    assert!(!paths.dir().exists(), "nothing may be written");
    assert!(!walk.out.contains("Email"), "{}", walk.out);
}

#[test]
fn test_an_unreachable_site_stops_before_the_email() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .fail(TransportError::Connect("host not found".into()));
    assert_site_stop(&fake, "isn't reachable from this machine");
}

#[test]
fn test_a_site_that_isnt_cloud_stops_before_the_email() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .reply(200, json!({"deploymentType": "Server"}));
    assert_site_stop(&fake, "only Jira Cloud is supported");
}

#[test]
fn test_a_site_that_isnt_jira_stops_before_the_email() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .respond(crate::jira::Response::new(200, "<html>a blog</html>"));
    assert_site_stop(&fake, "doesn't look like a Jira site");
}

#[test]
fn test_three_rejections_stop_and_write_nothing() {
    let dir = TestDir::new("setup-401x3");
    let paths = dir.paths();
    let fake = FakeJira::new();
    cloud(&fake);
    for _ in 0..3 {
        rejected(&fake);
    }
    let lines = format!("acme\n{EMAIL}\n\n\n{HAPPY}");
    let walk = walk(&fake, &paths, &lines, &["a", "b", "c", TOKEN], &[]);
    let message = failed(walk.result);
    assert!(message.contains("3 times"), "{message}");
    assert_eq!(
        fake.requests().len(),
        4,
        "serverInfo and three /myself, nothing after"
    );
    assert!(!paths.dir().exists());
}

#[test]
fn test_a_401_then_success_carries_on_to_the_projects() {
    let dir = TestDir::new("setup-401ok");
    let paths = dir.paths();
    let fake = FakeJira::new();
    cloud(&fake);
    rejected(&fake);
    myself(&fake, "Ada Lovelace", Some(EMAIL));
    key(&fake, "ENG", "Engineering");
    perms(&fake, "ENG", true, true);
    let lines = format!("acme\n{EMAIL}\n\n\nENG\n\n\n");
    let walk = walk(&fake, &paths, &lines, &["wrong", TOKEN], &[]);
    walk.result.unwrap();
    assert_eq!(crate::secret::read(&paths).unwrap().as_deref(), Some(TOKEN));
    assert!(!walk.out.contains("wrong"), "{}", walk.out);
    fake.assert_done();
}
