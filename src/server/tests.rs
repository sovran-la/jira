//! The server as a client sees it: `initialize` instructions and
//! `tools/list`, driven in-process through a loopback transport.

use super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, TransportError};
use crate::tools::TOOL_NAMES;
use crate::tools::gate::NOT_SET_UP;
use serde_json::{Value, json};
use sml_mcps::{JsonRpcMessage, McpError, Transport};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

fn config() -> Config {
    Config {
        site: "https://acme.atlassian.net".into(),
        email: "you@acme.com".into(),
        default_project: "OPS".into(),
        projects: vec!["ENG".into(), "OPS".into()],
    }
}

fn names_request() -> Request {
    Request::get("/rest/api/3/project/search")
        .query("keys", "ENG")
        .query("keys", "OPS")
        .query("maxResults", "2")
}

#[test]
fn test_instructions_list_keys_names_and_the_default() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search").reply(
        200,
        json!({"values": [
            {"id": "2", "key": "OPS", "name": "Operations"},
            {"id": "1", "key": "ENG", "name": "SDK Engineering"},
        ]}),
    );
    let text = instructions(&AppContext::ready(config(), fake.client()));
    assert_eq!(fake.requests(), [names_request()]);
    assert!(
        text.contains("- ENG - SDK Engineering\n- OPS - Operations (default)\n"),
        "{text}"
    );
    assert!(text.contains("https://acme.atlassian.net"), "{text}");
    assert!(
        text.contains("A `project` argument left out means OPS"),
        "{text}"
    );
    assert!(text.contains("raw: true"), "{text}");
    assert!(!text.contains("couldn't be fetched"), "{text}");
}

#[test]
fn test_a_key_jira_did_not_name_is_listed_alone() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search").reply(
        200,
        json!({"values": [{"id": "1", "key": "ENG", "name": "Engineering"}]}),
    );
    let text = instructions(&AppContext::ready(config(), fake.client()));
    assert!(
        text.contains("- ENG - Engineering\n- OPS (default)\n"),
        "{text}"
    );
}

#[test]
fn test_instructions_fall_back_to_keys_when_the_lookup_fails() {
    let failures: [fn(&FakeJira); 3] = [
        |fake| {
            fake.on(Method::Get, "/rest/api/3/project/search")
                .fail(TransportError::Connect("offline".into()))
        },
        |fake| {
            fake.on(Method::Get, "/rest/api/3/project/search")
                .reply(401, json!({}))
        },
        |fake| {
            for _ in 0..2 {
                fake.on(Method::Get, "/rest/api/3/project/search")
                    .reply(429, json!({}));
            }
        },
    ];
    for fail in failures {
        let fake = FakeJira::new();
        fail(&fake);
        let text = instructions(&AppContext::ready(config(), fake.client()));
        assert!(text.contains("- ENG\n- OPS (default)\n"), "{text}");
        assert!(text.contains("Project names couldn't be fetched"), "{text}");
        // A 429 at startup is retried at once, never waited out.
        assert!(fake.sleeps().is_empty(), "{:?}", fake.sleeps());
        fake.assert_done();
    }
}

#[test]
fn test_not_set_up_instructions_say_to_run_install() {
    let text = instructions(&AppContext::not_set_up());
    assert!(text.contains(NOT_SET_UP), "{text}");
    assert!(
        text.contains("run sovran_jira install in a terminal"),
        "{text}"
    );
}

#[test]
fn test_gated_instructions_carry_the_gate_message() {
    let text = instructions(&AppContext::gated("run `chmod 600 /x/token`"));
    assert!(text.ends_with("run `chmod 600 /x/token`"), "{text}");
}

struct Loopback {
    inbound: VecDeque<JsonRpcMessage>,
    outbound: Vec<JsonRpcMessage>,
}

impl Transport for Loopback {
    fn read(&mut self) -> sml_mcps::Result<JsonRpcMessage> {
        self.inbound.pop_front().ok_or(McpError::TransportClosed)
    }

    fn write(&mut self, message: &JsonRpcMessage) -> sml_mcps::Result<()> {
        self.outbound.push(message.clone());
        Ok(())
    }

    fn close(&mut self) -> sml_mcps::Result<()> {
        Ok(())
    }
}

/// Run `messages` through a built server and return every reply as JSON.
fn drive(instructions: &str, context: &mut AppContext, messages: Vec<Value>) -> Vec<Value> {
    let mut server = build_server(instructions.to_string()).expect("server builds");
    let count = messages.len();
    let inbound = messages
        .into_iter()
        .map(|m| serde_json::from_value(m).expect("a JSON-RPC message"))
        .collect();
    let transport = Arc::new(Mutex::new(Loopback {
        inbound,
        outbound: Vec::new(),
    }));
    for _ in 0..count {
        server
            .process_one(transport.clone(), context)
            .expect("processes");
    }
    let outbound = transport.lock().unwrap().outbound.clone();
    outbound
        .iter()
        .map(|m| serde_json::to_value(m).unwrap())
        .collect()
}

fn session_messages(call: Value) -> Vec<Value> {
    vec![
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "test", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": call}),
    ]
}

fn reply(replies: &[Value], id: i64) -> &Value {
    replies
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no reply {id} in {replies:?}"))
}

#[test]
fn test_initialize_and_tools_list_over_the_protocol() {
    let mut context = AppContext::not_set_up();
    let text = instructions(&context);
    let replies = drive(
        &text,
        &mut context,
        session_messages(json!({"name": "jira_view", "arguments": {"key": "ENG-1"}})),
    );
    let init = &reply(&replies, 1)["result"];
    assert_eq!(init["serverInfo"]["name"], "sovran-jira");
    assert_eq!(init["instructions"], text);

    let tools = reply(&replies, 2)["result"]["tools"]
        .as_array()
        .unwrap()
        .clone();
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    let mut expected = TOOL_NAMES.to_vec();
    expected.sort_unstable();
    assert_eq!(names, expected);
    for tool in &tools {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert!(
            tool["inputSchema"]["properties"]["raw"].is_object(),
            "{tool}"
        );
        assert!(tool["description"].as_str().unwrap().len() > 20, "{tool}");
    }

    let call = &reply(&replies, 3)["result"];
    assert_eq!(call["content"][0]["text"], NOT_SET_UP);
    assert!(call.get("isError").is_none_or(|e| e == false), "{call}");
}

/// Only configured projects' keys and the site's browse URLs become smart
/// links (review R-03), so the schema the agent reads must not promise every
/// bare key.
#[test]
fn test_markdown_fields_say_which_keys_become_smart_links() {
    let mut context = AppContext::not_set_up();
    let replies = drive(
        "x",
        &mut context,
        session_messages(json!({"name": "jira_view", "arguments": {"key": "ENG-1"}})),
    );
    let tools = &reply(&replies, 2)["result"]["tools"];
    let tool = |name: &str| {
        tools
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .clone()
    };
    let links = "Issue keys of the configured projects, and full browse URLs on the Jira site, \
                 become smart links.";
    let fields = [
        ("jira_comment", "body", "The comment, in markdown."),
        ("jira_create", "description", "The body, in markdown."),
        (
            "jira_edit",
            "description",
            "The new body, in markdown; replaces the whole description. An empty string \
             clears it.",
        ),
    ];
    for (name, field, what) in fields {
        let description = &tool(name)["inputSchema"]["properties"][field]["description"];
        assert_eq!(*description, format!("{what} {links}"), "{name}.{field}");
    }
    assert_eq!(
        tool("jira_comment")["description"],
        "Add a comment to a Jira issue. The body is markdown; issue keys of the configured \
         projects, and full browse URLs on the Jira site, become smart links."
    );
    let all = tools.to_string().to_lowercase();
    assert!(!all.contains("bare issue keys"), "{all}");
}

#[test]
fn test_schema_violations_are_error_results_over_the_protocol() {
    let fake = FakeJira::new();
    let mut context = AppContext::ready(config(), fake.client());
    let replies = drive(
        "x",
        &mut context,
        session_messages(json!({"name": "jira_search", "arguments": {"jql": "x", "limit": 500}})),
    );
    let call = &reply(&replies, 3)["result"];
    assert_eq!(call["isError"], true, "{call}");
    assert!(fake.requests().is_empty());
}

#[test]
fn test_a_tool_call_reaches_jira_through_the_session() {
    let fake = FakeJira::new();
    fake.on(Method::Post, "/rest/api/3/issue/ENG-1/comment")
        .reply(201, json!({"id": "5"}));
    let mut context = AppContext::ready(config(), fake.client());
    let replies = drive(
        "x",
        &mut context,
        session_messages(
            json!({"name": "jira_comment", "arguments": {"key": "ENG-1", "body": "Hi"}}),
        ),
    );
    let call = &reply(&replies, 3)["result"];
    assert_eq!(
        call["content"][0]["text"],
        "Commented on ENG-1 (comment 5).\nhttps://acme.atlassian.net/browse/ENG-1"
    );
    fake.assert_done();
}
