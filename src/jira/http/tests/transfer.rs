//! Uploads and downloads over the real transport: extra headers, the
//! multipart body as it arrives, and a download streamed to a sink.

use super::stub::{Stub, ok_json, reply};
use super::{EMAIL, TOKEN};
use crate::jira::http::{HttpJira, basic_auth};
use crate::jira::{Client, ErrorKind, FilePart, Jira, Method, Request};
use serde_json::json;
use std::io::{self, Write};

fn upload_request() -> Request {
    Request::new(Method::Post, "/rest/api/3/issue/ENG-1/attachments")
        .header("X-Atlassian-Token", "no-check")
        .file(FilePart {
            file_name: "notes.txt".into(),
            bytes: b"line one\r\nline two\x00\xff".to_vec(),
        })
}

#[test]
fn test_an_upload_is_one_multipart_part_with_the_extra_header() {
    let stub = Stub::start(vec![ok_json(&json!([{"id": "10001"}]))]);
    let jira = HttpJira::new(&stub.url, EMAIL, TOKEN);
    let response = jira.send(&upload_request()).unwrap();
    assert_eq!(response.status, 200);

    let seen = stub.seen().remove(0);
    assert_eq!(
        (seen.method.as_str(), seen.target.as_str()),
        ("POST", "/rest/api/3/issue/ENG-1/attachments")
    );
    assert_eq!(seen.header("x-atlassian-token"), Some("no-check"));
    assert_eq!(
        seen.header("authorization"),
        Some(basic_auth(EMAIL, TOKEN).as_str())
    );
    let content_type = seen.header("content-type").unwrap();
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap_or_else(|| panic!("not multipart: {content_type}"));
    let mut expected = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; \
         filename=\"notes.txt\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    expected.extend_from_slice(b"line one\r\nline two\x00\xff");
    expected.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    assert_eq!(seen.body, expected);
}

#[test]
fn test_extra_headers_go_on_ordinary_calls_too() {
    let stub = Stub::start(vec![reply(204, &[], "")]);
    let jira = HttpJira::new(&stub.url, EMAIL, TOKEN);
    let request = Request::delete("/rest/api/3/attachment/5").header("X-Test", "yes");
    assert_eq!(jira.send(&request).unwrap().status, 204);
    assert_eq!(stub.seen().remove(0).header("x-test"), Some("yes"));
}

#[test]
fn test_a_download_streams_the_body_to_the_sink_and_returns_none_of_it() {
    let body = "x".repeat(300 * 1024);
    let stub = Stub::start(vec![reply(
        200,
        &[("Content-Type", "application/pdf")],
        &body,
    )]);
    let jira = HttpJira::new(&stub.url, EMAIL, TOKEN);
    let mut sink = Vec::new();
    let response = jira
        .download(&Request::get("/rest/api/3/attachment/content/7"), &mut sink)
        .unwrap();
    assert_eq!(response.status, 200);
    assert!(response.body.is_empty());
    assert_eq!(
        response.header_value("content-type"),
        Some("application/pdf")
    );
    assert_eq!(sink, body.as_bytes());

    let seen = stub.seen().remove(0);
    assert_eq!(seen.target, "/rest/api/3/attachment/content/7");
    assert_eq!(seen.header("accept"), Some("*/*"));
    assert_eq!(
        seen.header("authorization"),
        Some(basic_auth(EMAIL, TOKEN).as_str())
    );
}

#[test]
fn test_a_failed_download_keeps_its_error_body_out_of_the_sink() {
    let stub = Stub::start(vec![reply(
        404,
        &[("Content-Type", "application/json")],
        r#"{"errorMessages":["The attachment does not exist"]}"#,
    )]);
    let client = Client::new(HttpJira::new(&stub.url, EMAIL, TOKEN));
    let mut sink = Vec::new();
    let err = client
        .download(
            "downloading attachment 7",
            &Request::get("/rest/api/3/attachment/content/7"),
            &mut sink,
        )
        .unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::NotFound {
            error_messages: vec!["The attachment does not exist".into()]
        }
    );
    assert!(sink.is_empty());
}

#[test]
fn test_a_download_follows_a_redirect_without_the_credentials() {
    // Jira answers attachment content with a redirect to its media host,
    // which authorises by a token in the URL; the account's own credentials
    // must not go there.
    let stub = Stub::start(vec![
        reply(303, &[("Location", "/media/file/7?token=abc")], ""),
        reply(200, &[], "file bytes"),
    ]);
    let jira = HttpJira::new(&stub.url, EMAIL, TOKEN);
    let mut sink = Vec::new();
    let response = jira
        .download(&Request::get("/rest/api/3/attachment/content/7"), &mut sink)
        .unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(sink, b"file bytes");
    let seen = stub.seen();
    assert!(seen[0].header("authorization").is_some());
    assert_eq!(seen[1].target, "/media/file/7?token=abc");
    assert_eq!(seen[1].header("authorization"), None);
}

/// Takes `room` bytes, then refuses every write.
struct Full {
    taken: Vec<u8>,
    room: usize,
}

impl Write for Full {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.taken.len() + buf.len() > self.room {
            return Err(io::Error::other("full"));
        }
        self.taken.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn test_a_sink_that_refuses_stops_the_download() {
    let body = "y".repeat(200 * 1024);
    let stub = Stub::start(vec![reply(200, &[], &body)]);
    let jira = HttpJira::new(&stub.url, EMAIL, TOKEN);
    let mut sink = Full {
        taken: Vec::new(),
        room: 100 * 1024,
    };
    let err = jira
        .download(&Request::get("/rest/api/3/attachment/content/7"), &mut sink)
        .unwrap_err();
    assert!(
        err.to_string()
            .contains("writing the download failed: full"),
        "{err}"
    );
    assert!(sink.taken.len() <= 100 * 1024);
}
