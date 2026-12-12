use super::{SITE, call, ok, ready};
use crate::adf::markdown_to_adf;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use serde_json::{Value, json};

const PATH: &str = "/rest/api/3/issue/ENG-1/comment";

#[test]
fn test_comment_sends_the_markdown_as_adf() {
    let fake = FakeJira::new();
    fake.on(Method::Post, PATH)
        .reply(201, json!({"id": "10010"}));
    let reply = ok(call(
        "jira_comment",
        json!({"key": "ENG-1", "body": "Blocked on ENG-2, see `x`"}),
        &ready(&fake),
    ));
    assert_eq!(
        fake.requests(),
        [Request::post(
            PATH,
            json!({"body": markdown_to_adf("Blocked on ENG-2, see `x`", SITE, &super::config().projects)})
        )]
    );
    assert_eq!(
        reply,
        format!("Commented on ENG-1 (comment 10010).\n{SITE}/browse/ENG-1")
    );
}

#[test]
fn test_raw_returns_the_new_comment() {
    let fake = FakeJira::new();
    let body = json!({"id": "10010", "body": {"type": "doc"}});
    fake.on(Method::Post, PATH).reply(201, body.clone());
    let reply = ok(call(
        "jira_comment",
        json!({"key": "ENG-1", "body": "x", "raw": true}),
        &ready(&fake),
    ));
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap(), body);
}
