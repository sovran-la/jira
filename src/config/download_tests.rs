//! `download_dir`: optional, so 0.1 configs still load, and resolved to the
//! default under the home directory when absent.

use super::test_dir::TestDir;
use super::*;

const OLD: &str = "# ~/.sovran/jira/config.toml - written by `sovran_jira install`\n\
site = \"https://acme.atlassian.net\"\n\
email = \"you@acme.com\"\n\
default_project = \"ENG\"\n\
projects = [\"ENG\"]\n";

fn config(download_dir: Option<&str>) -> Config {
    Config {
        site: "https://acme.atlassian.net".into(),
        email: "you@acme.com".into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into()],
        download_dir: download_dir.map(str::to_string),
    }
}

#[test]
fn test_a_config_written_by_0_1_loads_without_a_download_dir() {
    let dir = TestDir::new("config-0.1");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.dir()).unwrap();
    std::fs::write(paths.config_file(), OLD).unwrap();
    let loaded = Config::load(&paths).unwrap().unwrap();
    assert_eq!(loaded, config(None));
    let home = Path::new("/home/ada");
    assert_eq!(
        loaded.download_dir(Some(home)).unwrap(),
        PathBuf::from("/home/ada/Downloads/sovran_jira")
    );
}

#[test]
fn test_without_a_download_dir_nothing_new_is_written() {
    let dir = TestDir::new("config-no-dl");
    let paths = dir.paths();
    config(None).save(&paths).unwrap();
    assert_eq!(std::fs::read_to_string(paths.config_file()).unwrap(), OLD);
}

#[test]
fn test_a_download_dir_round_trips() {
    let dir = TestDir::new("config-dl");
    let paths = dir.paths();
    let with = config(Some("/data/jira files"));
    with.save(&paths).unwrap();
    let text = std::fs::read_to_string(paths.config_file()).unwrap();
    assert!(
        text.ends_with("download_dir = \"/data/jira files\"\n"),
        "{text}"
    );
    assert_eq!(Config::load(&paths).unwrap(), Some(with));
}

#[test]
fn test_a_configured_download_dir_wins_over_the_default() {
    let resolved = config(Some("/data/jira")).download_dir(Some(Path::new("/home/ada")));
    assert_eq!(resolved.unwrap(), PathBuf::from("/data/jira"));
    let without_home = config(Some("/data/jira")).download_dir(None);
    assert_eq!(without_home.unwrap(), PathBuf::from("/data/jira"));
}

#[test]
fn test_a_relative_download_dir_is_refused_not_resolved() {
    let message = config(Some("Downloads/jira"))
        .download_dir(Some(Path::new("/home/ada")))
        .unwrap_err();
    assert!(message.contains("isn't an absolute path"), "{message}");
    assert!(message.contains("sovran_jira install"), "{message}");
}

#[test]
fn test_no_download_dir_and_no_home_is_an_error() {
    let message = config(None).download_dir(None).unwrap_err();
    assert!(message.contains("$HOME isn't set"), "{message}");
}

#[test]
fn test_the_default_is_downloads_sovran_jira() {
    assert_eq!(
        default_download_dir(Path::new("/Users/ada")),
        PathBuf::from("/Users/ada/Downloads/sovran_jira")
    );
}
