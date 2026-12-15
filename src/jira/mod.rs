//! The Jira Cloud REST API v3: a blocking `ureq` client behind a trait (so tools
//! and setup can be tested against a fake), the response shapes the tools
//! read, and the assignee, issue type and link relation lookups.
//!
//! | piece | job |
//! |---|---|
//! | [`Jira`] | the transport trait: one [`Request`] in, one [`Response`] out |
//! | [`HttpJira`] | the real transport: `ureq`, the site URL, Basic auth |
//! | [`fake::FakeJira`] | the scripted transport tests use |
//! | [`Client`] | the logic over any transport: 429 retry, [`Error`] mapping, JSON |
//! | [`types`] | response shapes |
//! | [`issues`] | issue-level response shapes the tools read |
//! | [`attachments`] | attachment and watcher shapes |
//! | [`resolve`] | assignee, issue type and link relation lookups |
//!
//! ```no_run
//! use sovran_jira::jira::{Client, HttpJira, Request};
//!
//! let client = Client::new(HttpJira::new("https://acme.atlassian.net", "you@acme.com", "token"));
//! let me = client.myself()?;
//! let issue: serde_json::Value =
//!     client.json("reading ENG-1", &Request::get("/rest/api/3/issue/ENG-1"))?;
//! # Ok::<(), sovran_jira::jira::Error>(())
//! ```

mod api;
pub mod attachments;
mod client;
mod error;
pub mod fake;
mod http;
pub mod issues;
mod multipart;
pub mod resolve;
mod transport;
pub mod types;

pub use client::{
    Client, DEFAULT_RETRY_AFTER, LOGIN_FAILED, LOGIN_REASON, MAX_RETRY_AFTER, SIGN_IN_DENIED,
    decode, login_failed, refused_sign_in, retry_after,
};
pub use error::{
    Error, ErrorKind, FORBIDDEN, MAYBE_APPLIED_ANONYMOUSLY, SIGN_IN_LOCKED, TOKEN_REJECTED,
};
pub use http::{CALL_TIMEOUT, CONNECT_TIMEOUT, HttpJira, TRANSFER_TIMEOUT, basic_auth};
pub use transport::{
    API_PREFIX, FilePart, Jira, Method, Request, Response, TransportError, sink_failed,
};
