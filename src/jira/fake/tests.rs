//! The fake itself: matching, ordering, recording, and failing loudly.

use super::*;
use serde_json::json;

fn status(fake: &FakeJira, request: &Request) -> u16 {
    fake.send(request).expect("scripted response").status
}

#[test]
fn test_replies_are_used_once_in_order() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(200, json!({}));
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(401, json!({}));
    let request = Request::get("/rest/api/3/myself");
    assert_eq!(status(&fake, &request), 200);
    assert_eq!(status(&fake, &request), 401);
    fake.assert_done();
}

#[test]
fn test_method_and_path_must_both_match() {
    let fake = FakeJira::new();
    fake.on(Method::Post, "/rest/api/3/issue")
        .reply(201, json!({}));
    fake.on(Method::Get, "/rest/api/3/issue/ENG-1")
        .reply(200, json!({}));
    assert_eq!(status(&fake, &Request::get("/rest/api/3/issue/ENG-1")), 200);
    assert_eq!(
        status(&fake, &Request::post("/rest/api/3/issue", json!({}))),
        201
    );
}

#[test]
fn test_query_pairs_select_a_reply_and_extra_pairs_are_allowed() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .query("query", "OPS")
        .reply(200, json!({"n": "ops"}));
    fake.on(Method::Get, "/rest/api/3/project/search")
        .query("query", "ENG")
        .reply(200, json!({"n": "eng"}));
    let eng = Request::get("/rest/api/3/project/search")
        .query("query", "ENG")
        .query("maxResults", "50");
    let body = fake.send(&eng).unwrap().text();
    assert_eq!(body, r#"{"n":"eng"}"#);
    assert_eq!(
        fake.pending(),
        vec!["GET /rest/api/3/project/search?query=OPS"]
    );
}

#[test]
fn test_requests_are_recorded_with_bodies() {
    let fake = FakeJira::new();
    fake.on(Method::Post, "/rest/api/3/issue/ENG-1/comment")
        .reply(201, json!({}));
    let request = Request::post("/rest/api/3/issue/ENG-1/comment", json!({"body": "hi"}));
    fake.send(&request).unwrap();
    assert_eq!(fake.requests(), vec![request]);
}

#[test]
fn test_respond_keeps_headers_and_raw_bodies() {
    let fake = FakeJira::new();
    fake.on(Method::Delete, "/rest/api/3/issueLink/1")
        .respond(Response::new(204, "").header("X-Thing", "1"));
    let response = fake
        .send(&Request::delete("/rest/api/3/issueLink/1"))
        .unwrap();
    assert_eq!(response.status, 204);
    assert_eq!(response.header_value("x-thing"), Some("1"));
    assert!(response.body.is_empty());
}

#[test]
fn test_fail_returns_the_transport_error() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .fail(TransportError::Tls("bad certificate".into()));
    assert_eq!(
        fake.send(&Request::get("/rest/api/3/serverInfo")),
        Err(TransportError::Tls("bad certificate".into()))
    );
}

#[test]
#[should_panic(expected = "FakeJira: unexpected request GET /rest/api/3/myself")]
fn test_an_unexpected_request_panics() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .reply(200, json!({}));
    let _ = fake.send(&Request::get("/rest/api/3/myself"));
}

#[test]
fn test_the_panic_names_what_was_still_scripted_and_the_request_is_recorded() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .reply(200, json!({}));
    let probe = fake.clone();
    let caught = std::panic::catch_unwind(move || {
        let _ = probe.send(&Request::get("/rest/api/3/myself").query("a", "b c"));
    });
    let message = caught.unwrap_err();
    let message = message.downcast_ref::<String>().expect("string panic");
    assert!(
        message.contains("GET /rest/api/3/myself?a=b c"),
        "{message}"
    );
    assert!(message.contains("GET /rest/api/3/serverInfo"), "{message}");
    // The lock wasn't poisoned, and the stray request is on the record.
    assert_eq!(fake.requests().len(), 1);
}

#[test]
#[should_panic(expected = "never requested")]
fn test_assert_done_panics_on_leftovers() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(200, json!({}));
    fake.assert_done();
}

#[test]
fn test_clones_share_state_across_threads() {
    let fake = FakeJira::new();
    for _ in 0..8 {
        fake.on(Method::Get, "/rest/api/3/myself")
            .reply(200, json!({}));
    }
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let fake = fake.clone();
            std::thread::spawn(move || status(&fake, &Request::get("/rest/api/3/myself")))
        })
        .collect();
    for handle in handles {
        assert_eq!(handle.join().unwrap(), 200);
    }
    assert_eq!(fake.requests().len(), 8);
    fake.assert_done();
}

#[test]
fn test_client_records_sleeps_instead_of_sleeping() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .respond(Response::json(429, &json!({})).header("Retry-After", "59"));
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(200, json!({"accountId": "a"}));
    let started = std::time::Instant::now();
    fake.client().myself().unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(fake.sleeps(), vec![Duration::from_secs(59)]);
}
