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
fn test_serve_without_setup_lists_every_tool_and_gates_calls() {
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
            "jira_attach",
            "jira_attachment",
            "jira_comment",
            "jira_create",
            "jira_delete",
            "jira_edit",
            "jira_link",
            "jira_search",
            "jira_transition",
            "jira_view",
            "jira_watch"
        ]
    );

    let call = &reply(3)["result"];
    assert_eq!(call["content"][0]["text"], NOT_SET_UP, "{call}");
    assert!(call.get("isError").is_none_or(|e| e == false), "{call}");
}

/// The plan's "run install, then try again": a server started before the
/// setup existed uses it on the next call, through the real transport, with
/// the token just written. Its instructions said nothing was set up, so that
/// first reply also carries the projects, once.
#[cfg(unix)]
#[test]
fn test_setup_written_after_start_is_used_on_the_next_call() {
    use common::stub::Stub;
    use std::os::unix::fs::PermissionsExt;

    let home = TempHome::new("serve-reload");
    let mut serve = Serve::start(&home.0);
    serve.send(
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": {"name": "test", "version": "0"}}}),
    );
    serve.next_json();
    serve.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let comment = |id: i64| {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
            "name": "jira_comment", "arguments": {"key": "ENG-1", "body": "Hi"}}})
    };

    serve.send(&comment(2));
    let gated = serve.next_json();
    assert_eq!(gated["result"]["content"][0]["text"], NOT_SET_UP, "{gated}");

    // What install writes: the config, and the token alone, mode 0600.
    let stub = Stub::replies(&[
        ("201 Created", r#"{"id": "5"}"#),
        (
            "200 OK",
            r#"{"values": [{"id": "1", "key": "ENG", "name": "Engineering"}]}"#,
        ),
        ("201 Created", r#"{"id": "6"}"#),
    ]);
    let state = home.0.join(".sovran/jira");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(
        state.join("config.toml"),
        format!(
            "site = \"{}\"\nemail = \"you@acme.com\"\ndefault_project = \"ENG\"\n\
             projects = [\"ENG\"]\n",
            stub.url
        ),
    )
    .unwrap();
    std::fs::write(state.join("token"), "s3cret\n").unwrap();
    std::fs::set_permissions(state.join("token"), std::fs::Permissions::from_mode(0o600)).unwrap();

    serve.send(&comment(3));
    let reply = serve.next_json();
    let content = reply["result"]["content"].as_array().expect("content");
    assert_eq!(content.len(), 2, "{reply}");
    assert_eq!(
        content[0]["text"],
        format!("Commented on ENG-1 (comment 5).\n{}/browse/ENG-1", stub.url),
        "{reply}"
    );
    let note = content[1]["text"].as_str().expect("note");
    assert!(note.contains("instructions are out of date"), "{note}");
    assert!(note.contains("\n- ENG - Engineering (default)\n"), "{note}");
    let seen = stub.seen();
    assert_eq!(
        seen.request_line,
        "POST /rest/api/3/issue/ENG-1/comment HTTP/1.1"
    );
    // base64("you@acme.com:s3cret")
    assert_eq!(
        seen.authorization.as_deref(),
        Some("Basic eW91QGFjbWUuY29tOnMzY3JldA==")
    );
    assert_eq!(
        stub.seen().request_line,
        "GET /rest/api/3/project/search?keys=ENG&maxResults=1 HTTP/1.1"
    );

    serve.send(&comment(4));
    let again = serve.next_json();
    let content = again["result"]["content"].as_array().expect("content");
    assert_eq!(content.len(), 1, "{again}");
    assert_eq!(
        content[0]["text"],
        format!("Commented on ENG-1 (comment 6).\n{}/browse/ENG-1", stub.url)
    );
    assert_eq!(
        stub.seen().request_line,
        "POST /rest/api/3/issue/ENG-1/comment HTTP/1.1"
    );

    serve.hang_up();
    assert!(serve.wait().success());
}
