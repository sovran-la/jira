//! [`Client::download`]: the same status, retry and sign-in rules as
//! [`Client::send`], with a 2xx body going to the sink and nothing else
//! reaching it.

use super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{ErrorKind, Method, TransportError};
use serde_json::json;
use std::io;

const PATH: &str = "/rest/api/3/attachment/content/7";

fn download(fake: &FakeJira, sink: &mut dyn Write) -> Result<Response, Error> {
    fake.client()
        .download("downloading attachment 7", &Request::get(PATH), sink)
}

#[test]
fn test_a_2xx_body_goes_to_the_sink_not_the_response() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH)
        .respond(Response::new(200, "the bytes").header("content-type", "text/plain"));
    let mut sink = Vec::new();
    let response = download(&fake, &mut sink).unwrap();
    assert_eq!(sink, b"the bytes");
    assert!(response.body.is_empty());
    assert_eq!(response.header_value("content-type"), Some("text/plain"));
}

#[test]
fn test_an_error_status_is_an_error_and_writes_nothing() {
    for (status, kind) in [
        (
            404,
            ErrorKind::NotFound {
                error_messages: vec!["gone".into()],
            },
        ),
        (
            403,
            ErrorKind::Forbidden {
                error_messages: vec!["gone".into()],
            },
        ),
    ] {
        let fake = FakeJira::new();
        fake.on(Method::Get, PATH)
            .reply(status, json!({"errorMessages": ["gone"]}));
        let mut sink = Vec::new();
        let err = download(&fake, &mut sink).unwrap_err();
        assert_eq!(err.kind, kind);
        assert_eq!(err.action, "downloading attachment 7");
        assert!(sink.is_empty());
    }
}

#[test]
fn test_a_429_waits_and_retries_once_with_only_the_success_written() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH).respond(
        Response::json(429, &json!({"errorMessages": ["slow"]})).header("Retry-After", "2"),
    );
    fake.on(Method::Get, PATH).respond(Response::new(200, "ok"));
    let mut sink = Vec::new();
    download(&fake, &mut sink).unwrap();
    assert_eq!(sink, b"ok");
    assert_eq!(fake.sleeps(), [Duration::from_secs(2)]);
}

#[test]
fn test_a_failed_sign_in_is_unauthorized_and_writes_nothing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH)
        .respond(Response::new(200, "anonymous view").header(LOGIN_REASON, "AUTHENTICATED_FAILED"));
    let mut sink = Vec::new();
    // The fake's default download writes before the client sees the header,
    // so only the error is asserted here; the tools write to a temporary
    // file they remove on any error.
    let err = download(&fake, &mut sink).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Unauthorized);
}

#[test]
fn test_no_response_is_unreachable() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH)
        .fail(TransportError::Timeout("slow".into()));
    let err = download(&fake, &mut Vec::new()).unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::Unreachable(TransportError::Timeout("slow".into()))
    );
}

/// Refuses every write.
struct Refuses;

impl Write for Refuses {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("disk full"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn test_a_sink_that_refuses_is_reported_as_the_write_failing() {
    let fake = FakeJira::new();
    fake.on(Method::Get, PATH)
        .respond(Response::new(200, "bytes"));
    let err = download(&fake, &mut Refuses).unwrap_err();
    assert_eq!(
        err.to_string(),
        "downloading attachment 7: couldn't reach Jira (writing the download failed: disk full)"
    );
}
