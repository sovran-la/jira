//! `sovran_jira serve` as an MCP client runs it, on a machine where nothing
//! is set up: HOME is an empty directory, so no config, no token and no
//! network. The child is bounded by a deadline and killed and reaped on
//! every path, so a hang fails the test instead of hanging CI.

mod common;

use common::{Serve, TempHome};
use serde_json::{Value, json};

const NOT_SET_UP: &str = "sovran_jira hasn't been set up on this computer yet. \
Ask the user to run sovran_jira install in a terminal and follow the prompts, then try again.";

#[test]
fn test_serve_without_setup_lists_seven_tools_and_gates_calls() {
    let home = TempHome::new("serve-it");
    let mut serve = Serve::start(&home.0);

    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "test", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"name": "jira_search", "arguments": {"jql": "project = ENG"}}}),
    ];
    for message in &messages {
        serve.send(message);
    }
    serve.hang_up();

    let output = serve.rest().join("\n");
    let status = serve.wait();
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
