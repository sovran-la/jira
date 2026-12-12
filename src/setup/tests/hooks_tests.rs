//! The pieces the real hooks decide with: terminal check, `--client` parsing,
//! and which MCP clients the recap lists.

use super::*;
use crate::config::test_dir::TestDir;
use crate::setup::{client_selectors, found_clients, require_terminal};
use sml_mcps::cli::clients_under;

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

#[test]
fn test_install_refuses_without_a_terminal() {
    let stop = require_terminal(false).unwrap_err();
    assert!(matches!(stop, Stop::NotATerminal));
    let message = stop.to_string();
    assert!(message.contains("has to be run in a terminal"), "{message}");
    assert!(message.ends_with("Nothing was changed."), "{message}");
}

#[test]
fn test_install_goes_ahead_in_a_terminal() {
    require_terminal(true).unwrap();
}

#[test]
fn test_client_selectors_read_both_spellings() {
    assert!(client_selectors(&[]).is_empty());
    assert_eq!(
        client_selectors(&strings(&["--client", "cursor", "--client=codex"])),
        ["cursor", "codex"]
    );
    assert_eq!(
        client_selectors(&strings(&["--connect", "host:1", "--client", "vs-code"])),
        ["vs-code"]
    );
    assert!(client_selectors(&strings(&["--client"])).is_empty());
}

#[test]
fn test_found_clients_lists_only_those_on_this_machine() {
    let home = TestDir::new("clients");
    std::fs::create_dir_all(home.path().join(".claude")).unwrap();
    std::fs::create_dir_all(home.path().join(".cursor")).unwrap();
    let clients = clients_under(home.path());
    assert_eq!(found_clients(&clients, &[]), ["Claude Code", "Cursor"]);
}

#[test]
fn test_found_clients_narrows_to_the_selected_ones() {
    let home = TestDir::new("clients-selected");
    std::fs::create_dir_all(home.path().join(".claude")).unwrap();
    std::fs::create_dir_all(home.path().join(".cursor")).unwrap();
    let clients = clients_under(home.path());
    assert_eq!(found_clients(&clients, &strings(&["cursor"])), ["Cursor"]);
    // Selected but not installed: the harness writes nothing there either.
    assert!(found_clients(&clients, &strings(&["windsurf"])).is_empty());
}

#[test]
fn test_found_clients_on_an_empty_machine_is_empty() {
    let home = TestDir::new("clients-none");
    assert!(found_clients(&clients_under(home.path()), &[]).is_empty());
}
