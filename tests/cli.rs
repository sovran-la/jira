//! The binary as a user or an MCP client runs it.
//!
//! `install` and `uninstall` are deliberately not run here: both touch the real
//! MCP client configs in the home directory of whoever runs the tests.

mod common;

use common::{BIN, Serve, TempHome};
use std::process::Command;

#[test]
fn test_help_lists_every_command() {
    let output = Command::new(BIN)
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(output.status.success(), "{output:?}");

    let help = String::from_utf8(output.stdout).expect("utf-8 help");
    for command in ["install", "uninstall", "serve", "health"] {
        assert!(
            help.lines()
                .any(|line| line.split_whitespace().next() == Some(command)),
            "`{command}` missing from help:\n{help}"
        );
    }
    assert!(help.contains("Jira Cloud"), "description missing:\n{help}");
}

#[test]
fn test_an_unknown_command_fails() {
    let output = Command::new(BIN).arg("frobnicate").output().expect("run");
    assert!(!output.status.success(), "{output:?}");
}

#[test]
fn test_health_fails_when_nothing_is_set_up() {
    // An empty home: no config, no token, so no request is ever made.
    let home = std::env::temp_dir().join(format!("sovran_jira-cli-health-{}", std::process::id()));
    std::fs::create_dir_all(&home).expect("create temp home");
    let output = Command::new(BIN)
        .arg("health")
        .env("HOME", &home)
        .output()
        .expect("run health");
    let _ = std::fs::remove_dir_all(&home);
    assert!(!output.status.success(), "{output:?}");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("FAIL  config: "), "{stdout}");
    assert!(stdout.contains("FAIL  token: "), "{stdout}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("2 health checks failed"), "{stderr}");
}

#[test]
fn test_serve_answers_initialize_and_exits_when_stdin_closes() {
    // An empty HOME: a real setup in the tester's home would send the
    // startup lookup to a real Jira site. Every read and the exit are bounded
    // by a deadline, and the child is killed and reaped on every path.
    let home = TempHome::new("cli-it");
    let mut serve = Serve::start(&home.0);
    serve.send(&serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "0" }
        }
    }));
    let response = serve.next_json();

    // Closing stdin is how a client hangs up; the server must notice and exit.
    serve.hang_up();
    let status = serve.wait();

    assert_eq!(response["id"], 1, "{response}");
    assert_eq!(
        response["result"]["serverInfo"]["name"], "sovran-jira",
        "{response}"
    );
    assert_eq!(
        response["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION"),
        "{response}"
    );
    assert!(status.success(), "serve exited with {status}");
}
