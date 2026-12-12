//! The narrow seam between this crate and Jira: one request in, one response
//! (or a transport failure) out. [`super::HttpJira`] implements it over
//! `ureq`; [`super::fake::FakeJira`] implements it from a script. Everything
//! above it (status mapping, the 429 retry, JSON decoding) lives in
//! [`super::Client`], so the fake exercises the same code the real site does.

use serde_json::Value;
use std::fmt;

#[cfg(test)]
mod tests;

/// Sends one request to the configured Jira site. Base URL and credentials
/// belong to the implementation, not to [`Request`].
///
/// Every HTTP status, 4xx and 5xx included, comes back as `Ok(Response)`;
/// `Err` means no response arrived at all.
pub trait Jira: Send + Sync {
    fn send(&self, request: &Request) -> Result<Response, TransportError>;
}

/// The HTTP methods the Jira REST API v3 calls here use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
        }
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One call to the REST API: a method, a path under `/rest/api/3/`, query
/// pairs (unencoded; the transport encodes them) and an optional JSON body.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: Method,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub body: Option<Value>,
}

/// Every path this crate sends starts here.
pub const API_PREFIX: &str = "/rest/api/3/";

impl Request {
    /// # Panics
    /// When `path` doesn't start with [`API_PREFIX`] or contains `?` or `#`:
    /// a programming error, and one that would otherwise reach the network.
    pub fn new(method: Method, path: impl Into<String>) -> Self {
        let path = path.into();
        assert!(
            path.starts_with(API_PREFIX) && !path.contains(['?', '#']),
            "Jira request path must start with {API_PREFIX} and carry no query: {path:?}"
        );
        Self {
            method,
            path,
            query: Vec::new(),
            body: None,
        }
    }

    pub fn get(path: impl Into<String>) -> Self {
        Self::new(Method::Get, path)
    }

    pub fn post(path: impl Into<String>, body: Value) -> Self {
        Self::new(Method::Post, path).body(body)
    }

    pub fn put(path: impl Into<String>, body: Value) -> Self {
        Self::new(Method::Put, path).body(body)
    }

    pub fn delete(path: impl Into<String>) -> Self {
        Self::new(Method::Delete, path)
    }

    /// Append one query pair. Repeats are kept, in order.
    pub fn query(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.query.push((key.into(), value.into()));
        self
    }

    pub fn body(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }

    /// The first value for `key` in the query, if any.
    pub fn query_value(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// What came back: the status, the headers (names lowercased) and the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// A response with `status` and a raw body.
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.into(),
        }
    }

    /// A response with `status` and `body` serialized as JSON.
    pub fn json(status: u16, body: &Value) -> Self {
        Self::new(status, body.to_string()).header("content-type", "application/json")
    }

    /// Add a header; the name is stored lowercased.
    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_ascii_lowercase(), value.into()));
        self
    }

    /// The first value of header `name`, matched case-insensitively.
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The body as text, invalid UTF-8 replaced.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// No response arrived. The message is for people, not for matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// DNS failed, the connection was refused or reset, and the like.
    Connect(String),
    /// A connect or read deadline passed.
    Timeout(String),
    /// The TLS handshake or certificate check failed.
    Tls(String),
    /// Anything else that stopped the exchange (a malformed reply, say).
    Other(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(m) => write!(f, "could not connect: {m}"),
            Self::Timeout(m) => write!(f, "timed out: {m}"),
            Self::Tls(m) => write!(f, "TLS failed: {m}"),
            Self::Other(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for TransportError {}
