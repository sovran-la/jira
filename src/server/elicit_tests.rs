//! `jira_delete` through the real server: the client's declared
//! capabilities decide whether it may be asked, and the question and answer
//! travel as `elicitation/create` over the transport, as in real use.

use super::tests::config;
use super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Response};
use serde_json::{Value, json};
use sml_mcps::{JsonRpcMessage, McpError, Transport};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// A client that answers every `elicitation/create` with `answer`.
struct Client {
    inbound: VecDeque<JsonRpcMessage>,
    outbound: Vec<Value>,
    answer: Value,
}

impl Transport for Client {
    fn read(&mut self) -> sml_mcps::Result<JsonRpcMessage> {
        self.inbound.pop_front().ok_or(McpError::TransportClosed)
    }

    fn write(&mut self, message: &JsonRpcMessage) -> sml_mcps::Result<()> {
        let value = serde_json::to_value(message).unwrap();
        if value["method"] == "elicitation/create" {
            let reply = json!({"jsonrpc": "2.0", "id": value["id"], "result": self.answer});
            self.inbound
                .push_front(serde_json::from_value(reply).expect("a response"));
        }
        self.outbound.push(value);
        Ok(())
    }

    fn close(&mut self) -> sml_mcps::Result<()> {
        Ok(())
    }
}

/// Initialize with `capabilities`, call `jira_delete` on ENG-1, and return
/// everything the server wrote.
fn session(capabilities: Value, answer: Value, fake: &FakeJira) -> Vec<Value> {
    exchange(
        capabilities,
        answer,
        fake,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "jira_delete", "arguments": {"key": "ENG-1"}}}),
    )
}

/// Initialize with `capabilities`, send `request` (id 2), and return
/// everything the server wrote.
fn exchange(capabilities: Value, answer: Value, fake: &FakeJira, request: Value) -> Vec<Value> {
    let mut server = build_server("x".into()).expect("server builds");
    let mut context = AppContext::ready(config(), fake.client());
    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": capabilities,
            "clientInfo": {"name": "test", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        request,
    ];
    let transport = Arc::new(Mutex::new(Client {
        inbound: messages
            .iter()
            .map(|m| serde_json::from_value(m.clone()).unwrap())
            .collect(),
        outbound: Vec::new(),
        answer,
    }));
    for _ in 0..messages.len() {
        server
            .process_one(transport.clone(), &mut context)
            .expect("processes");
    }
    transport.lock().unwrap().outbound.clone()
}

fn issue_then_gone(fake: &FakeJira) {
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .query("fields", "summary,issuetype,subtasks")
        .reply(
            200,
            json!({"key": "ENG-1", "fields": {"summary": "Old", "issuetype": {"name": "Task"}}}),
        );
    fake.on(Method::Delete, "/rest/api/3/issue/ENG-1")
        .respond(Response::new(204, ""));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(404, json!({}));
}

fn result(written: &[Value]) -> &Value {
    &written
        .iter()
        .find(|m| m["id"] == 2 && m.get("result").is_some())
        .unwrap_or_else(|| panic!("no tool result in {written:?}"))["result"]
}

#[test]
fn test_a_client_with_form_elicitation_is_asked_and_its_yes_deletes() {
    let fake = FakeJira::new();
    issue_then_gone(&fake);
    let written = session(
        json!({"elicitation": {"form": {}}}),
        json!({"action": "accept", "content": {"confirm": true}}),
        &fake,
    );
    let asked = written
        .iter()
        .find(|m| m["method"] == "elicitation/create")
        .expect("the user was asked");
    assert_eq!(
        asked["params"]["message"],
        "Delete ENG-1, 'Old' (Task)? This can't be undone."
    );
    assert_eq!(
        asked["params"]["requestedSchema"]["required"],
        json!(["confirm"])
    );
    let result = result(&written);
    assert!(result.get("isError").is_none_or(|e| e == false), "{result}");
    assert!(
        result["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Deleted ENG-1, 'Old' (Task)"),
        "{result}"
    );
    fake.assert_done();
}

#[test]
fn test_an_empty_elicitation_capability_means_form_and_a_decline_deletes_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1").reply(
        200,
        json!({"key": "ENG-1", "fields": {"summary": "Old", "issuetype": {"name": "Task"}}}),
    );
    let written = session(
        json!({"elicitation": {}}),
        json!({"action": "decline"}),
        &fake,
    );
    assert!(written.iter().any(|m| m["method"] == "elicitation/create"));
    assert_eq!(
        result(&written)["content"][0]["text"],
        "Nothing was deleted: the user declined. ENG-1 is unchanged."
    );
    assert!(fake.requests().iter().all(|r| r.method != Method::Delete));
}

#[test]
fn test_a_client_without_form_elicitation_is_never_asked_and_nothing_is_sent() {
    for capabilities in [
        json!({}),
        json!({"elicitation": {"url": {}}}),
        json!({"sampling": {}}),
    ] {
        let fake = FakeJira::new();
        let written = session(
            capabilities.clone(),
            json!({"action": "accept", "content": {"confirm": true}}),
            &fake,
        );
        assert!(
            written.iter().all(|m| m["method"] != "elicitation/create"),
            "{capabilities}"
        );
        let text = result(&written)["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(
            text.starts_with("This client can't show a confirmation"),
            "{text}"
        );
        assert_eq!(fake.requests(), [], "{capabilities}");
    }
}

/// The deleting tools are marked destructive in `tools/list`, and the
/// others carry no such hint.
#[test]
fn test_tools_list_marks_only_the_deleting_tools_destructive() {
    let written = exchange(
        json!({}),
        json!({}),
        &FakeJira::new(),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    );
    let tools = result(&written)["tools"].as_array().unwrap().clone();
    let mut destructive: Vec<&str> = tools
        .iter()
        .filter(|tool| tool["annotations"]["destructiveHint"] == true)
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    destructive.sort_unstable();
    let mut expected: Vec<&str> = crate::tools::DESTRUCTIVE.to_vec();
    expected.sort_unstable();
    assert_eq!(destructive, expected);
}
