//! `sovran_jira serve` as an MCP client runs it, on a machine where nothing
//! is set up: HOME is an empty directory, so no config, no token and no
//! network. The child is bounded by a deadline and killed and reaped on
//! every path, so a hang fails the test instead of hanging CI.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_sovran_jira");
const DEADLINE: Duration = Duration::from_secs(20);

const NOT_SET_UP: &str = "sovran_jira hasn't been set up on this computer yet. \
Ask the user to run sovran_jira install in a terminal and follow the prompts, then try again.";

/// An empty directory removed on drop.
struct TempHome(PathBuf);

impl TempHome {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("sovran_jira-serve-it-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp home");
        Self(dir)
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Kills and reaps the child however the test ends, panics included.
struct Reaper(Child);

impl Drop for Reaper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn test_serve_without_setup_lists_seven_tools_and_gates_calls() {
    let home = TempHome::new();
    let mut child = Reaper(
        Command::new(BIN)
            .arg("serve")
            .env("HOME", &home.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn serve"),
    );

    // Read stdout on a thread so the deadline below holds even if the server
    // never writes or never exits.
    let mut stdout = child.0.stdout.take().expect("stdout");
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stdout.read_to_string(&mut out);
        let _ = sender.send(out);
    });

    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "test", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"name": "jira_search", "arguments": {"jql": "project = ENG"}}}),
    ];
    {
        let mut stdin = child.0.stdin.take().expect("stdin");
        for message in &messages {
            writeln!(stdin, "{message}").expect("write request");
        }
        // Dropping stdin closes it: the client hanging up.
    }

    let output = receiver
        .recv_timeout(DEADLINE)
        .expect("serve didn't finish its replies and exit within the deadline");
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.0.try_wait().expect("poll serve") {
            break status;
        }
        assert!(
            started.elapsed() < DEADLINE,
            "serve didn't exit after stdin closed"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "serve exited with {status}");

    let replies: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON-RPC line"))
        .collect();
    let reply = |id: i64| {
        replies
            .iter()
            .find(|r| r["id"] == id)
            .unwrap_or_else(|| panic!("no reply {id} in {output}"))
    };

    let instructions = reply(1)["result"]["instructions"]
        .as_str()
        .expect("instructions");
    assert!(instructions.contains(NOT_SET_UP), "{instructions}");

    let mut names: Vec<&str> = reply(2)["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "jira_comment",
            "jira_create",
            "jira_edit",
            "jira_link",
            "jira_search",
            "jira_transition",
            "jira_view"
        ]
    );

    let call = &reply(3)["result"];
    assert_eq!(call["content"][0]["text"], NOT_SET_UP, "{call}");
    assert!(call.get("isError").is_none_or(|e| e == false), "{call}");
}
