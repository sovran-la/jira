//! A set-up home and an initialized `serve` session, for the stdio tests
//! that call tools.

use super::stub::Stub;
use super::{Serve, TempHome};
use serde_json::{Value, json};

/// A home with a 0.1-style config (no `download_dir`) pointing at `site`,
/// and a `0600` token.
#[cfg(unix)]
pub fn set_up(home: &TempHome, site: &str) {
    use std::os::unix::fs::PermissionsExt;
    let state = home.0.join(".sovran/jira");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(
        state.join("config.toml"),
        format!(
            "site = \"{site}\"\nemail = \"you@acme.com\"\ndefault_project = \"ENG\"\n\
             projects = [\"ENG\"]\n"
        ),
    )
    .unwrap();
    std::fs::write(state.join("token"), "s3cret\n").unwrap();
    std::fs::set_permissions(state.join("token"), std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// What `serve` asks before it answers `initialize`: the projects' names.
pub const STARTUP: (&str, &str) = (
    "200 OK",
    r#"{"values": [{"id": "1", "key": "ENG", "name": "Engineering"}]}"#,
);

pub fn assert_startup(stub: &Stub) {
    assert_eq!(
        stub.seen().request_line,
        "GET /rest/api/3/project/search?keys=ENG&maxResults=1 HTTP/1.1"
    );
}

pub fn initialize(serve: &mut Serve, capabilities: Value) {
    serve.send(
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": capabilities,
        "clientInfo": {"name": "test", "version": "0"}}}),
    );
    serve.next_json();
    serve.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
}

/// Call tool `name` with `arguments` as request `id`, and return its text.
pub fn call(serve: &mut Serve, id: u64, name: &str, arguments: Value) -> String {
    serve.send(&json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": name, "arguments": arguments}}));
    let reply = serve.next_json();
    assert_eq!(reply["id"], id, "{reply}");
    reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text in {reply}"))
        .to_string()
}
