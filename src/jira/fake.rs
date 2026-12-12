//! A scripted [`Jira`] for tests: no network, every request recorded.
//!
//! Public, not `#[cfg(test)]`, so unit tests anywhere in the crate and the
//! integration tests under `tests/` can all use it. Nothing in the server
//! constructs one.
//!
//! ```
//! use serde_json::json;
//! use sovran_jira::jira::fake::FakeJira;
//! use sovran_jira::jira::{Method, Response};
//!
//! let fake = FakeJira::new();
//! fake.on(Method::Get, "/rest/api/3/myself")
//!     .reply(200, json!({"accountId": "abc", "displayName": "Ada"}));
//! fake.on(Method::Get, "/rest/api/3/project/search")
//!     .query("query", "ENG")
//!     .respond(Response::json(429, &json!({})).header("Retry-After", "2"));
//! fake.on(Method::Get, "/rest/api/3/project/search")
//!     .reply(200, json!({"values": [{"id": "1", "key": "ENG", "name": "Engineering"}]}));
//!
//! let client = fake.client(); // 429 waits are recorded, never slept
//! assert_eq!(client.myself().unwrap().display_name, "Ada");
//! assert_eq!(client.search_projects("ENG").unwrap().values[0].key, "ENG");
//!
//! assert_eq!(fake.requests()[0].path, "/rest/api/3/myself");
//! assert_eq!(fake.requests()[1].query_value("query"), Some("ENG"));
//! assert_eq!(fake.sleeps(), [std::time::Duration::from_secs(2)]);
//! fake.assert_done();
//! ```
//!
//! Each scripted reply is used once, in the order scripted among those that
//! match. A request nothing matches panics, naming the request and what was
//! still scripted, so a test fails loudly at the call that went wrong.

use super::client::Client;
use super::transport::{Jira, Method, Request, Response, TransportError};
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

#[cfg(test)]
mod tests;

/// The fake. Clones share one script and one record.
#[derive(Clone, Default)]
pub struct FakeJira {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    script: Vec<Scripted>,
    requests: Vec<Request>,
    sleeps: Vec<Duration>,
}

struct Scripted {
    method: Method,
    path: String,
    query: Vec<(String, String)>,
    outcome: Result<Response, TransportError>,
}

impl Scripted {
    fn matches(&self, request: &Request) -> bool {
        self.method == request.method
            && self.path == request.path
            && self.query.iter().all(|pair| request.query.contains(pair))
    }

    fn describe(&self) -> String {
        describe(self.method, &self.path, &self.query)
    }
}

fn describe(method: Method, path: &str, query: &[(String, String)]) -> String {
    let query: Vec<String> = query.iter().map(|(k, v)| format!("{k}={v}")).collect();
    if query.is_empty() {
        format!("{method} {path}")
    } else {
        format!("{method} {path}?{}", query.join("&"))
    }
}

impl FakeJira {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start scripting a reply to `method path`. Finish with
    /// [`On::reply`], [`On::respond`] or [`On::fail`].
    pub fn on(&self, method: Method, path: &str) -> On<'_> {
        On {
            fake: self,
            method,
            path: path.to_string(),
            query: Vec::new(),
        }
    }

    /// A [`Client`] over this fake whose 429 waits are recorded in
    /// [`FakeJira::sleeps`] rather than slept.
    pub fn client(&self) -> Client {
        let fake = self.clone();
        Client::new(self.clone()).with_sleep(move |wait| fake.lock().sleeps.push(wait))
    }

    /// Every request sent so far, in order.
    pub fn requests(&self) -> Vec<Request> {
        self.lock().requests.clone()
    }

    /// Every 429 wait a [`FakeJira::client`] asked for, in order.
    pub fn sleeps(&self) -> Vec<Duration> {
        self.lock().sleeps.clone()
    }

    /// Descriptions of the replies scripted but not yet used.
    pub fn pending(&self) -> Vec<String> {
        self.lock().script.iter().map(Scripted::describe).collect()
    }

    /// Panic unless every scripted reply was used.
    #[track_caller]
    pub fn assert_done(&self) {
        let pending = self.pending();
        assert!(
            pending.is_empty(),
            "FakeJira: scripted replies never requested: {pending:#?}"
        );
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A test that panicked mid-call must not hide its own message behind
        // a poisoned-lock panic in the next assertion.
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Jira for FakeJira {
    fn send(&self, request: &Request) -> Result<Response, TransportError> {
        let mut state = self.lock();
        state.requests.push(request.clone());
        let found = state.script.iter().position(|s| s.matches(request));
        let Some(index) = found else {
            let pending: Vec<String> = state.script.iter().map(Scripted::describe).collect();
            drop(state);
            panic!(
                "FakeJira: unexpected request {}\nbody: {:?}\nstill scripted: {pending:#?}",
                describe(request.method, &request.path, &request.query),
                request.body,
            );
        };
        state.script.remove(index).outcome
    }
}

/// A reply being scripted; see [`FakeJira::on`].
#[must_use = "a scripted reply does nothing until reply, respond or fail is called"]
pub struct On<'a> {
    fake: &'a FakeJira,
    method: Method,
    path: String,
    query: Vec<(String, String)>,
}

impl On<'_> {
    /// Only match requests carrying this query pair (others may be present).
    pub fn query(mut self, key: &str, value: &str) -> Self {
        self.query.push((key.to_string(), value.to_string()));
        self
    }

    /// Reply with `status` and `body` as JSON.
    pub fn reply(self, status: u16, body: Value) {
        self.respond(Response::json(status, &body));
    }

    /// Reply with exactly `response` (headers, a non-JSON body, an empty 204).
    pub fn respond(self, response: Response) {
        self.finish(Ok(response));
    }

    /// Fail the request with `error`, as if no response arrived.
    pub fn fail(self, error: TransportError) {
        self.finish(Err(error));
    }

    fn finish(self, outcome: Result<Response, TransportError>) {
        self.fake.lock().script.push(Scripted {
            method: self.method,
            path: self.path,
            query: self.query,
            outcome,
        });
    }
}
