//! The real `ureq` transport against a stub HTTP server on 127.0.0.1, so the
//! wiring (method, path, query encoding, auth, body, statuses, failures) is
//! proven without any external network.

use super::*;
use crate::jira::{Client, ErrorKind};
use serde_json::{Value, json};
use std::io::Read;
use std::net::TcpListener;
use stub::{Stub, ok_json, reply};

mod stub;
mod transfer;

const EMAIL: &str = "you@acme.com";
const TOKEN: &str = "ATATT-token";

#[test]
fn test_get_sends_path_encoded_query_auth_and_accept() {
    let stub = Stub::start(vec![ok_json(&json!({"issues": []}))]);
    let jira = HttpJira::new(&stub.url, EMAIL, TOKEN);
    let jql = r#"project = ENG AND summary ~ "it's broken" & more/+?"#;
    let request = Request::get("/rest/api/3/search/jql")
        .query("jql", jql)
        .query("maxResults", "20");
    let response = jira.send(&request).unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.text(), r#"{"issues":[]}"#);
    assert_eq!(
        response.header_value("content-type"),
        Some("application/json")
    );

    let seen = stub.seen().remove(0);
    assert_eq!(seen.method, "GET");
    assert_eq!(
        seen.target,
        "/rest/api/3/search/jql?jql=project%20%3D%20ENG%20AND%20summary%20~%20\
         %22it%27s%20broken%22%20%26%20more%2F%2B%3F&maxResults=20"
    );
    assert_eq!(
        seen.header("authorization"),
        Some(basic_auth(EMAIL, TOKEN).as_str())
    );
    assert_eq!(seen.header("accept"), Some("application/json"));
    let agent = seen.header("user-agent").unwrap();
    assert_eq!(agent, concat!("sovran_jira/", env!("CARGO_PKG_VERSION")));
    assert!(seen.body.is_empty());
}

#[test]
fn test_project_query_with_spaces_through_the_client() {
    let stub = Stub::start(vec![ok_json(&json!({"values": [], "isLast": true}))]);
    let client = Client::new(HttpJira::new(&stub.url, EMAIL, TOKEN));
    let page = client.search_projects("Platform Team").unwrap();
    assert!(page.values.is_empty());
    let seen = stub.seen().remove(0);
    assert_eq!(
        seen.target,
        "/rest/api/3/project/search?query=Platform%20Team"
    );
}

#[test]
fn test_post_sends_the_json_body() {
    let stub = Stub::start(vec![reply(201, &[], r#"{"id":"10001","key":"ENG-9"}"#)]);
    let jira = HttpJira::new(&stub.url, EMAIL, TOKEN);
    let body = json!({"fields": {"summary": "Fix \"the\" thing", "labels": ["a b"]}});
    let response = jira
        .send(&Request::post("/rest/api/3/issue", body.clone()))
        .unwrap();
    assert_eq!(response.status, 201);
    let seen = stub.seen().remove(0);
    assert_eq!(
        (seen.method.as_str(), seen.target.as_str()),
        ("POST", "/rest/api/3/issue")
    );
    assert!(
        seen.header("content-type")
            .unwrap()
            .starts_with("application/json")
    );
    assert_eq!(serde_json::from_slice::<Value>(&seen.body).unwrap(), body);
}

#[test]
fn test_put_and_delete_and_an_empty_post() {
    let stub = Stub::start(vec![
        reply(204, &[], ""),
        reply(204, &[], ""),
        reply(204, &[], ""),
    ]);
    let jira = HttpJira::new(&stub.url, EMAIL, TOKEN);
    let put = Request::put("/rest/api/3/issue/ENG-1", json!({"fields": {}}));
    assert_eq!(jira.send(&put).unwrap().status, 204);
    let delete = Request::delete("/rest/api/3/issueLink/5");
    assert_eq!(jira.send(&delete).unwrap().status, 204);
    let empty = Request::new(Method::Post, "/rest/api/3/issue/ENG-1/notify");
    assert!(jira.send(&empty).unwrap().body.is_empty());
    let seen = stub.seen();
    assert_eq!(seen[0].method, "PUT");
    assert_eq!(
        serde_json::from_slice::<Value>(&seen[0].body).unwrap(),
        json!({"fields": {}})
    );
    assert_eq!(
        (seen[1].method.as_str(), seen[1].target.as_str()),
        ("DELETE", "/rest/api/3/issueLink/5")
    );
    assert_eq!(seen[2].method, "POST");
    assert!(seen[2].body.is_empty());
}

#[test]
fn test_anonymous_sends_no_authorization() {
    let stub = Stub::start(vec![ok_json(&json!({"deploymentType": "Cloud"}))]);
    let client = Client::new(HttpJira::anonymous(&format!("{}/", stub.url)));
    assert!(client.server_info().unwrap().is_cloud());
    let seen = stub.seen().remove(0);
    assert_eq!(
        seen.target, "/rest/api/3/serverInfo",
        "trailing / on the site is dropped"
    );
    assert_eq!(seen.header("authorization"), None);
}

#[test]
fn test_with_timeouts_still_authenticates() {
    let stub = Stub::start(vec![ok_json(&json!({"values": []}))]);
    let second = Duration::from_secs(1);
    let jira = HttpJira::with_timeouts(&stub.url, EMAIL, TOKEN, second, second);
    assert_eq!(
        jira.send(&Request::get("/rest/api/3/myself"))
            .unwrap()
            .status,
        200
    );
    let seen = stub.seen().remove(0);
    assert_eq!(
        seen.header("authorization"),
        Some(basic_auth(EMAIL, TOKEN).as_str())
    );
}

#[test]
fn test_with_timeouts_gives_up_on_a_silent_server_after_its_own_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut sink = Vec::new();
        let _ = stream.read_to_end(&mut sink);
    });
    let short = Duration::from_millis(300);
    let jira = HttpJira::with_timeouts(&url, EMAIL, TOKEN, short, short);
    let started = std::time::Instant::now();
    let err = jira.send(&Request::get("/rest/api/3/myself")).unwrap_err();
    assert!(matches!(err, TransportError::Timeout(_)), "{err:?}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    drop(jira);
    server.join().unwrap();
}

#[test]
fn test_error_statuses_come_back_as_responses() {
    let stub = Stub::start(vec![
        reply(404, &[], r#"{"errorMessages":["Issue does not exist"]}"#),
        reply(500, &[], "<html>oops</html>"),
        reply(429, &[("Retry-After", "17")], ""),
    ]);
    let jira = HttpJira::new(&stub.url, EMAIL, TOKEN);
    let request = Request::get("/rest/api/3/issue/ENG-404");
    let not_found = jira.send(&request).unwrap();
    assert_eq!(not_found.status, 404);
    assert!(not_found.text().contains("Issue does not exist"));
    assert_eq!(jira.send(&request).unwrap().status, 500);
    let limited = jira.send(&request).unwrap();
    assert_eq!(limited.status, 429);
    assert_eq!(limited.header_value("Retry-After"), Some("17"));
    stub.seen();
}

#[test]
fn test_401_through_the_client_is_unauthorized() {
    let stub = Stub::start(vec![reply(401, &[], "")]);
    let client = Client::new(HttpJira::new(&stub.url, EMAIL, "expired"));
    assert_eq!(client.myself().unwrap_err().kind, ErrorKind::Unauthorized);
    stub.seen();
}

#[test]
fn test_connection_refused_is_a_connect_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener); // nothing listens there now
    let err = HttpJira::anonymous(&url)
        .send(&Request::get("/rest/api/3/serverInfo"))
        .unwrap_err();
    assert!(matches!(err, TransportError::Connect(_)), "{err:?}");
}

#[test]
fn test_a_silent_server_is_a_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        // Never answer; return once the client gives up and hangs up.
        let mut sink = Vec::new();
        let _ = stream.read_to_end(&mut sink);
    });
    let short = Duration::from_millis(300);
    let jira = HttpJira::build(&url, None, short, short);
    let err = jira
        .send(&Request::get("/rest/api/3/serverInfo"))
        .unwrap_err();
    assert!(matches!(err, TransportError::Timeout(_)), "{err:?}");
    drop(jira);
    server.join().unwrap();
}

#[test]
fn test_base64_matches_rfc_4648_vectors() {
    let cases = [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ];
    for (input, expected) in cases {
        assert_eq!(base64(input.as_bytes()), expected, "{input:?}");
    }
    assert_eq!(base64(&[0xfb, 0xff, 0xbf]), "+/+/");
    assert_eq!(base64(&[0, 0, 0]), "AAAA");
}

#[test]
fn test_basic_auth_header_value() {
    assert_eq!(
        basic_auth("Aladdin", "open sesame"),
        "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
    );
    assert_eq!(
        basic_auth("you@acme.com", "ATATT3x:y"),
        "Basic eW91QGFjbWUuY29tOkFUQVRUM3g6eQ=="
    );
}

#[test]
fn test_transport_error_mapping() {
    let io = |kind| ureq::Error::Io(std::io::Error::new(kind, "x"));
    assert!(matches!(
        transport_error(io(std::io::ErrorKind::TimedOut)),
        TransportError::Timeout(_)
    ));
    assert!(matches!(
        transport_error(io(std::io::ErrorKind::ConnectionRefused)),
        TransportError::Connect(_)
    ));
    assert_eq!(
        transport_error(ureq::Error::HostNotFound),
        TransportError::Connect("host not found".into())
    );
    assert!(matches!(
        transport_error(ureq::Error::ConnectionFailed),
        TransportError::Connect(_)
    ));
    assert!(matches!(
        transport_error(ureq::Error::Tls("bad")),
        TransportError::Tls(_)
    ));
    assert!(matches!(
        transport_error(ureq::Error::Timeout(ureq::Timeout::Connect)),
        TransportError::Timeout(_)
    ));
    assert!(matches!(
        transport_error(ureq::Error::TooManyRedirects),
        TransportError::Other(_)
    ));
}
