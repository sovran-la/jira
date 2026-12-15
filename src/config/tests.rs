use super::test_dir::TestDir;
use super::*;

fn sample() -> Config {
    Config {
        site: "https://acme.atlassian.net".into(),
        email: "you@acme.com".into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into(), "OPS".into()],
        download_dir: None,
    }
}

fn write_raw(paths: &Paths, text: &str) {
    std::fs::create_dir_all(paths.dir()).unwrap();
    std::fs::write(paths.config_file(), text).unwrap();
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn test_paths_at_names_both_files() {
    let paths = Paths::at("/tmp/x");
    assert_eq!(paths.dir(), Path::new("/tmp/x"));
    assert_eq!(paths.config_file(), Path::new("/tmp/x/config.toml"));
    assert_eq!(paths.token_file(), Path::new("/tmp/x/token"));
}

#[test]
fn test_paths_from_home_is_under_dot_sovran() {
    // Read-only use of $HOME: nothing is written.
    let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) else {
        return;
    };
    let paths = Paths::from_home().unwrap();
    assert_eq!(paths.dir(), PathBuf::from(home).join(".sovran/jira"));
}

#[test]
fn test_round_trip() {
    let dir = TestDir::new("config-round-trip");
    let paths = dir.paths();
    assert!(paths.dir().starts_with(dir.path()));
    sample().save(&paths).unwrap();
    assert_eq!(Config::load(&paths).unwrap(), Some(sample()));
}

#[test]
fn test_saved_file_is_the_plan_shape() {
    let dir = TestDir::new("config-shape");
    let paths = dir.paths();
    sample().save(&paths).unwrap();
    let text = std::fs::read_to_string(paths.config_file()).unwrap();
    assert_eq!(
        text,
        "# ~/.sovran/jira/config.toml - written by `sovran_jira install`\n\
         site = \"https://acme.atlassian.net\"\n\
         email = \"you@acme.com\"\n\
         default_project = \"ENG\"\n\
         projects = [\"ENG\", \"OPS\"]\n"
    );
    assert!(!text.contains("token"));
}

#[test]
fn test_the_plan_example_loads() {
    let dir = TestDir::new("config-plan-example");
    let paths = dir.paths();
    write_raw(
        &paths,
        "# ~/.sovran/jira/config.toml - written by `sovran_jira install`\n\
         site = \"https://acme.atlassian.net\"\nemail = \"you@acme.com\"\n\
         default_project = \"ENG\"\nprojects = [\"ENG\", \"OPS\"]\n",
    );
    assert_eq!(Config::load(&paths).unwrap(), Some(sample()));
}

#[test]
fn test_missing_file_is_none() {
    let dir = TestDir::new("config-missing");
    assert_eq!(Config::load(&dir.paths()).unwrap(), None);
}

#[test]
fn test_malformed_toml_names_the_path() {
    let dir = TestDir::new("config-malformed");
    let paths = dir.paths();
    write_raw(&paths, "site = \"https://acme.atlassian.net\nemail = ");
    let err = Config::load(&paths).unwrap_err();
    assert!(matches!(err, ConfigError::Parse { .. }), "{err:?}");
    let text = err.to_string();
    assert!(
        text.contains(&paths.config_file().display().to_string()),
        "{text}"
    );
    assert!(text.contains("sovran_jira install"), "{text}");
}

#[test]
fn test_missing_field_is_a_parse_error() {
    let dir = TestDir::new("config-missing-field");
    let paths = dir.paths();
    write_raw(
        &paths,
        "site = \"https://acme.atlassian.net\"\nemail = \"you@acme.com\"\n",
    );
    let err = Config::load(&paths).unwrap_err();
    assert!(matches!(err, ConfigError::Parse { .. }), "{err:?}");
    assert!(err.to_string().contains("default_project"), "{err}");
}

#[test]
fn test_wrong_type_is_a_parse_error() {
    let dir = TestDir::new("config-wrong-type");
    let paths = dir.paths();
    write_raw(
        &paths,
        "site = \"https://acme.atlassian.net\"\nemail = \"e\"\ndefault_project = \"ENG\"\nprojects = \"ENG\"\n",
    );
    assert!(matches!(
        Config::load(&paths),
        Err(ConfigError::Parse { .. })
    ));
}

#[test]
fn test_unknown_keys_are_ignored() {
    let dir = TestDir::new("config-unknown");
    let paths = dir.paths();
    write_raw(
        &paths,
        "site = \"https://acme.atlassian.net\"\nemail = \"you@acme.com\"\n\
         default_project = \"ENG\"\nprojects = [\"ENG\", \"OPS\"]\nlater = 1\n",
    );
    assert_eq!(Config::load(&paths).unwrap(), Some(sample()));
}

#[test]
fn test_default_not_in_projects_is_invalid_on_load() {
    let dir = TestDir::new("config-bad-default");
    let paths = dir.paths();
    write_raw(
        &paths,
        "site = \"https://acme.atlassian.net\"\nemail = \"e\"\ndefault_project = \"WEB\"\nprojects = [\"ENG\", \"OPS\"]\n",
    );
    let err = Config::load(&paths).unwrap_err();
    assert!(matches!(err, ConfigError::Invalid { .. }), "{err:?}");
    let text = err.to_string();
    assert!(text.contains("\"WEB\""), "{text}");
    assert!(text.contains("config.toml"), "{text}");
}

#[test]
fn test_empty_projects_is_invalid_on_load() {
    let dir = TestDir::new("config-empty-projects");
    let paths = dir.paths();
    write_raw(
        &paths,
        "site = \"https://acme.atlassian.net\"\nemail = \"e\"\ndefault_project = \"ENG\"\nprojects = []\n",
    );
    let err = Config::load(&paths).unwrap_err();
    assert!(err.to_string().contains("at least one project"), "{err}");
}

#[test]
fn test_invalid_config_is_not_saved() {
    let dir = TestDir::new("config-invalid-save");
    let paths = dir.paths();
    let mut config = sample();
    config.default_project = "WEB".into();
    assert!(matches!(
        config.save(&paths),
        Err(ConfigError::Invalid { .. })
    ));
    assert!(!paths.config_file().exists());
}

#[test]
fn test_unreadable_path_is_an_io_error() {
    let dir = TestDir::new("config-io");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.config_file()).unwrap(); // a directory, not a file
    let err = Config::load(&paths).unwrap_err();
    assert!(matches!(err, ConfigError::Io { .. }), "{err:?}");
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn test_save_overwrites_and_leaves_no_temp_file() {
    let dir = TestDir::new("config-overwrite");
    let paths = dir.paths();
    sample().save(&paths).unwrap();
    let mut changed = sample();
    changed.default_project = "OPS".into();
    changed.save(&paths).unwrap();
    assert_eq!(Config::load(&paths).unwrap(), Some(changed));
    assert_eq!(TestDir::names_in(paths.dir()), vec!["config.toml"]);
}

#[test]
fn test_failed_save_leaves_the_old_file_and_no_temp() {
    let dir = TestDir::new("config-failed-save");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.config_file()).unwrap(); // rename onto a dir fails
    assert!(matches!(sample().save(&paths), Err(ConfigError::Io { .. })));
    assert_eq!(TestDir::names_in(paths.dir()), vec!["config.toml"]);
    assert!(paths.config_file().is_dir());
}

#[cfg(unix)]
#[test]
fn test_save_creates_the_directory_0700_and_the_file_0600() {
    let dir = TestDir::new("config-modes");
    let paths = dir.paths();
    sample().save(&paths).unwrap();
    assert_eq!(mode_of(paths.dir()), 0o700);
    assert_eq!(mode_of(&paths.config_file()), 0o600);
}

#[test]
fn test_delete_is_idempotent() {
    let dir = TestDir::new("config-delete");
    let paths = dir.paths();
    sample().save(&paths).unwrap();
    Config::delete(&paths).unwrap();
    assert!(!paths.config_file().exists());
    Config::delete(&paths).unwrap();
    assert_eq!(Config::load(&paths).unwrap(), None);
}

#[test]
fn test_delete_in_a_missing_directory_is_fine() {
    let dir = TestDir::new("config-delete-nodir");
    Config::delete(&dir.paths()).unwrap();
}

#[test]
fn test_error_messages() {
    assert!(ConfigError::NoHome.to_string().contains("HOME"));
    let io = ConfigError::Io {
        path: "/x/config.toml".into(),
        source: io::Error::other("boom"),
    };
    assert_eq!(io.to_string(), "/x/config.toml: boom");
}
