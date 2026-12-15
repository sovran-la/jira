//! `site` must be `https://`: load and save both refuse anything else, since
//! every call sends the token as Basic auth.

use super::test_dir::TestDir;
use super::*;

fn with_site(site: &str) -> Config {
    Config {
        site: site.into(),
        email: "you@acme.com".into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into()],
        download_dir: None,
    }
}

fn write_with_site(paths: &Paths, site: &str) {
    std::fs::create_dir_all(paths.dir()).unwrap();
    let text = format!(
        "site = \"{site}\"\nemail = \"you@acme.com\"\ndefault_project = \"ENG\"\nprojects = [\"ENG\"]\n"
    );
    std::fs::write(paths.config_file(), text).unwrap();
}

/// The `Invalid` error for `site` names the file, the site, https, and the
/// rerun that fixes it.
#[track_caller]
fn assert_rejected_site(err: ConfigError, paths: &Paths, site: &str) {
    assert!(matches!(err, ConfigError::Invalid { .. }), "{err:?}");
    let text = err.to_string();
    assert_eq!(
        text,
        format!(
            "{}: `site` {site:?} must be an https:// address, like \
             \"https://acme.atlassian.net\": the API token is sent with every call and \
             must not go over plain http; rerun `sovran_jira install` to rewrite it",
            paths.config_file().display()
        )
    );
}

const REJECTED: [&str; 6] = [
    "http://acme.atlassian.net",
    "HTTP://acme.atlassian.net",
    "acme.atlassian.net",
    "https://",
    "https://  ",
    "",
];

#[test]
fn test_a_non_https_site_is_invalid_on_load() {
    for site in REJECTED {
        let dir = TestDir::new("config-http-load");
        let paths = dir.paths();
        write_with_site(&paths, site);
        let err = Config::load(&paths).unwrap_err();
        assert_rejected_site(err, &paths, site);
    }
}

#[test]
fn test_a_non_https_site_is_not_saved() {
    for site in REJECTED {
        let dir = TestDir::new("config-http-save");
        let paths = dir.paths();
        let err = with_site(site).save(&paths).unwrap_err();
        assert_rejected_site(err, &paths, site);
        assert!(!paths.dir().exists(), "nothing written for {site:?}");
    }
}

#[test]
fn test_a_non_https_site_does_not_replace_a_saved_config() {
    let dir = TestDir::new("config-http-keep");
    let paths = dir.paths();
    let good = with_site("https://acme.atlassian.net");
    good.save(&paths).unwrap();
    assert!(with_site("http://acme.atlassian.net").save(&paths).is_err());
    assert_eq!(Config::load(&paths).unwrap(), Some(good));
}

#[test]
fn test_an_https_site_is_accepted_on_load_and_save() {
    for site in [
        "https://acme.atlassian.net",
        "HTTPS://acme.atlassian.net",
        "https://jira.example.com:8443",
    ] {
        let config = with_site(site);
        assert_eq!(config.validate(), Ok(()), "{site}");
        let dir = TestDir::new("config-https");
        let paths = dir.paths();
        config.save(&paths).unwrap();
        assert_eq!(Config::load(&paths).unwrap(), Some(config), "{site}");
        write_with_site(&paths, site);
        assert_eq!(Config::load(&paths).unwrap(), Some(with_site(site)));
    }
}

#[test]
fn test_the_site_is_checked_before_the_projects() {
    let mut config = with_site("http://acme.atlassian.net");
    config.projects.clear();
    let message = config.validate().unwrap_err();
    assert!(message.starts_with("`site` "), "{message}");
}

/// Plain http to a loopback host never leaves the machine, so it is allowed;
/// the local test stubs depend on it.
#[test]
fn test_plain_http_is_accepted_for_a_loopback_host_only() {
    for site in [
        "http://127.0.0.1:5555",
        "http://127.0.0.1",
        "HTTP://localhost:8080",
        "http://LOCALHOST",
        "http://[::1]:8080",
        "http://[::1]",
    ] {
        let config = with_site(site);
        assert_eq!(config.validate(), Ok(()), "{site}");
        let dir = TestDir::new("config-loopback");
        let paths = dir.paths();
        config.save(&paths).unwrap();
        assert_eq!(Config::load(&paths).unwrap(), Some(config), "{site}");
    }
}

/// A name or address that only starts like a loopback host is not one.
#[test]
fn test_plain_http_to_a_lookalike_of_loopback_is_rejected() {
    for site in [
        "http://127.0.0.1.acme.com",
        "http://localhost.acme.com",
        "http://localhostx",
        "http://127.0.0.2",
        "http://10.0.0.1:8080",
        "http://[::1]x",
        "http://[::1",
        "http://",
        "http://127.0.0.1@acme.com",
        "http://localhost:80@acme.com",
    ] {
        let dir = TestDir::new("config-lookalike");
        let paths = dir.paths();
        let err = with_site(site).save(&paths).unwrap_err();
        assert_rejected_site(err, &paths, site);
    }
}
