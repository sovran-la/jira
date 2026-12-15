//! `jira_delete` through the real binary over stdio: the client declares
//! form elicitation, the server asks over the same pipe, and only the
//! client's ticked answer sends the DELETE. Bounded like `serve.rs`.

mod common;

use common::session::{STARTUP, assert_startup, initialize, set_up};
use common::stub::Stub;
use common::{Serve, TempHome};
use serde_json::json;

fn call_delete(serve: &mut Serve) {
    serve.send(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "jira_delete", "arguments": {"key": "ENG-1"}}}));
}

#[cfg(unix)]
#[test]
fn test_a_confirmed_delete_over_stdio() {
    let stub = Stub::replies(&[
        STARTUP,
        (
            "200 OK",
            r#"{"key": "ENG-1", "fields": {"summary": "Old", "issuetype": {"name": "Task"}}}"#,
        ),
        ("204 No Content", ""),
        (
            "404 Not Found",
            r#"{"errorMessages": ["Issue does not exist"]}"#,
        ),
    ]);
    let home = TempHome::new("serve-delete-yes");
    set_up(&home, &stub.url);
    let mut serve = Serve::start(&home.0);
    initialize(&mut serve, json!({"elicitation": {"form": {}}}));
    call_delete(&mut serve);

    let asked = serve.next_json();
    assert_eq!(asked["method"], "elicitation/create", "{asked}");
    assert_eq!(
        asked["params"]["message"],
        "Delete ENG-1, 'Old' (Task)? This can't be undone."
    );
    serve.send(&json!({"jsonrpc": "2.0", "id": asked["id"],
        "result": {"action": "accept", "content": {"confirm": true}}}));

    let reply = serve.next_json();
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default();
    assert!(text.starts_with("Deleted ENG-1, 'Old' (Task)"), "{reply}");
    assert_startup(&stub);
    assert_eq!(
        stub.seen().request_line,
        "GET /rest/api/3/issue/ENG-1?fields=summary%2Cissuetype%2Csubtasks HTTP/1.1"
    );
    assert_eq!(
        stub.seen().request_line,
        "DELETE /rest/api/3/issue/ENG-1?deleteSubtasks=false HTTP/1.1"
    );
    assert_eq!(
        stub.seen().request_line,
        "GET /rest/api/3/issue/ENG-1?fields=summary HTTP/1.1"
    );
    serve.hang_up();
    assert!(serve.wait().success());
}

#[cfg(unix)]
#[test]
fn test_a_client_without_elicitation_gets_the_refusal_and_jira_sees_nothing() {
    // The startup lookup, then one more reply that must stay unused.
    let stub = Stub::replies(&[STARTUP, ("500 Internal Server Error", "{}")]);
    let home = TempHome::new("serve-delete-unable");
    set_up(&home, &stub.url);
    let mut serve = Serve::start(&home.0);
    initialize(&mut serve, json!({}));
    call_delete(&mut serve);
    let reply = serve.next_json();
    assert_eq!(reply["id"], 2, "{reply}");
    assert_eq!(
        reply["result"]["content"][0]["text"],
        format!(
            "This client can't show a confirmation, so sovran_jira won't delete issues from \
             it. Delete ENG-1 in Jira: {}/browse/ENG-1",
            stub.url
        )
    );
    serve.hang_up();
    assert!(serve.wait().success());
    assert_startup(&stub);
    assert!(stub.try_seen().is_none(), "Jira was sent a request");
}
