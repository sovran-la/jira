//! Shared scaffolding for the setup tests: scripted terminal input, a hidden
//! token queue, and canned Jira replies.

mod account_tests;
mod projects_tests;
mod prompt_tests;
mod site_tests;

use super::Credentials;
use super::prompt::{HiddenInput, Prompt, Stop};
use crate::jira::Method;
use crate::jira::fake::FakeJira;
use serde_json::json;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{self, Cursor};

pub(super) const SITE: &str = "https://acme.atlassian.net";
pub(super) const EMAIL: &str = "you@acme.com";
pub(super) const TOKEN: &str = "tok-SECRET-1234567890";

/// Hidden answers in order; `None`, or running out, is end of input.
pub(super) struct Hidden(VecDeque<Option<String>>);

impl Hidden {
    pub(super) fn new(answers: &[&str]) -> Self {
        Self(answers.iter().map(|a| Some(a.to_string())).collect())
    }
}

impl HiddenInput for Hidden {
    fn read_hidden(&mut self) -> io::Result<Option<String>> {
        Ok(self.0.pop_front().flatten())
    }
}

/// Run `f` against a prompt fed `lines` and `tokens`; return its result and
/// everything printed.
pub(super) fn with_prompt<T>(
    lines: &str,
    tokens: &[&str],
    f: impl FnOnce(&mut Prompt<'_>) -> Result<T, Stop>,
) -> (Result<T, Stop>, String) {
    let mut input = Cursor::new(lines.as_bytes().to_vec());
    let mut out = Vec::new();
    let mut hidden = Hidden::new(tokens);
    let result = {
        let mut prompt = Prompt::new(&mut input, &mut out, &mut hidden);
        f(&mut prompt)
    };
    (result, String::from_utf8(out).expect("utf-8 output"))
}

pub(super) fn cloud(fake: &FakeJira) {
    fake.on(Method::Get, "/rest/api/3/serverInfo")
        .reply(200, json!({"baseUrl": SITE, "deploymentType": "Cloud"}));
}

pub(super) fn myself(fake: &FakeJira, name: &str, email: Option<&str>) {
    fake.on(Method::Get, "/rest/api/3/myself").reply(
        200,
        json!({"accountId": "acc-1", "displayName": name, "emailAddress": email}),
    );
}

pub(super) fn rejected(fake: &FakeJira) {
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(401, json!({"errorMessages": ["Unauthorized"]}));
}

/// `project/search?query=<query>` answering with `(key, name)` pairs.
pub(super) fn search(fake: &FakeJira, query: &str, found: &[(&str, &str)]) {
    let values: Vec<_> = found
        .iter()
        .enumerate()
        .map(|(n, (key, name))| json!({"id": n.to_string(), "key": key, "name": name}))
        .collect();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .query("query", query)
        .reply(200, json!({"values": values, "isLast": true}));
}

/// `mypermissions?projectKey=<key>` answering browse/create.
pub(super) fn perms(fake: &FakeJira, key: &str, browse: bool, create: bool) {
    fake.on(Method::Get, "/rest/api/3/mypermissions")
        .query("projectKey", key)
        .reply(
            200,
            json!({"permissions": {
                "BROWSE_PROJECTS": {"havePermission": browse},
                "CREATE_ISSUES": {"havePermission": create},
            }}),
        );
}

/// The paths of every request sent, in order.
pub(super) fn paths_sent(fake: &FakeJira) -> Vec<String> {
    fake.requests().into_iter().map(|r| r.path).collect()
}

/// `true` if `stop` is end of input.
pub(super) fn is_eof(stop: &Stop) -> bool {
    matches!(stop, Stop::Eof)
}

/// The `Failed` message, or a panic naming what it was instead.
#[track_caller]
pub(super) fn failed(result: Result<(), Stop>) -> String {
    match result {
        Err(Stop::Failed(message)) => message,
        other => panic!("expected Stop::Failed, got {other:?}"),
    }
}
