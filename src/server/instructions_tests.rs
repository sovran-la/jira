//! The `instructions` sent at initialize: keys, names and the default, the
//! fallback to keys alone, and the not-set-up text.

use super::tests::config;
use super::*;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request, TransportError};
use crate::tools::gate::NOT_SET_UP;
use serde_json::json;

fn names_request() -> Request {
    Request::get("/rest/api/3/project/search")
        .query("keys", "ENG")
        .query("keys", "OPS")
        .query("maxResults", "2")
}

#[test]
fn test_instructions_list_keys_names_and_the_default() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search").reply(
        200,
        json!({"values": [
            {"id": "2", "key": "OPS", "name": "Operations"},
            {"id": "1", "key": "ENG", "name": "SDK Engineering"},
        ]}),
    );
    let text = instructions(&AppContext::ready(config(), fake.client()));
    assert_eq!(fake.requests(), [names_request()]);
    assert!(
        text.contains("- ENG - SDK Engineering\n- OPS - Operations (default)\n"),
        "{text}"
    );
    assert!(text.contains("https://acme.atlassian.net"), "{text}");
    assert!(
        text.contains("A `project` argument left out means OPS"),
        "{text}"
    );
    assert!(text.contains("raw: true"), "{text}");
    assert!(!text.contains("couldn't be fetched"), "{text}");
}

#[test]
fn test_a_key_jira_did_not_name_is_listed_alone() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search").reply(
        200,
        json!({"values": [{"id": "1", "key": "ENG", "name": "Engineering"}]}),
    );
    let text = instructions(&AppContext::ready(config(), fake.client()));
    assert!(
        text.contains("- ENG - Engineering\n- OPS (default)\n"),
        "{text}"
    );
}

#[test]
fn test_instructions_fall_back_to_keys_when_the_lookup_fails() {
    let failures: [fn(&FakeJira); 3] = [
        |fake| {
            fake.on(Method::Get, "/rest/api/3/project/search")
                .fail(TransportError::Connect("offline".into()))
        },
        |fake| {
            fake.on(Method::Get, "/rest/api/3/project/search")
                .reply(401, json!({}))
        },
        |fake| {
            for _ in 0..2 {
                fake.on(Method::Get, "/rest/api/3/project/search")
                    .reply(429, json!({}));
            }
        },
    ];
    for fail in failures {
        let fake = FakeJira::new();
        fail(&fake);
        let text = instructions(&AppContext::ready(config(), fake.client()));
        assert!(text.contains("- ENG\n- OPS (default)\n"), "{text}");
        assert!(text.contains("Project names couldn't be fetched"), "{text}");
        // A 429 at startup is retried at once, never waited out.
        assert!(fake.sleeps().is_empty(), "{:?}", fake.sleeps());
        fake.assert_done();
    }
}

#[test]
fn test_not_set_up_instructions_say_to_run_install() {
    let text = instructions(&AppContext::not_set_up());
    assert!(text.contains(NOT_SET_UP), "{text}");
    assert!(
        text.contains("run sovran_jira install in a terminal"),
        "{text}"
    );
}

#[test]
fn test_gated_instructions_carry_the_gate_message() {
    let text = instructions(&AppContext::gated("run `chmod 600 /x/token`"));
    assert!(text.ends_with("run `chmod 600 /x/token`"), "{text}");
}

/// The whole text, word for word, in each of its three shapes.
#[test]
fn test_instructions_text_is_pinned() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/project/search").reply(
        200,
        json!({"values": [{"id": "1", "key": "ENG", "name": "Engineering"}]}),
    );
    let tail = "When the user names a project, use its key from this list. A `project` \
                argument left out means OPS. Issue keys look like OPS-123. Descriptions and \
                comments are written and shown as markdown. Any tool takes raw: true to \
                return Jira's JSON instead of a summary.";
    assert_eq!(
        instructions(&AppContext::ready(config(), fake.client())),
        format!(
            "Jira Cloud at https://acme.atlassian.net through the jira_* tools. The user's \
             regular projects (key - name):\n- ENG - Engineering\n- OPS (default)\n{tail}"
        )
    );

    let offline = FakeJira::new();
    offline
        .on(Method::Get, "/rest/api/3/project/search")
        .reply(401, json!({}));
    assert_eq!(
        instructions(&AppContext::ready(config(), offline.client())),
        format!(
            "Jira Cloud at https://acme.atlassian.net through the jira_* tools. The user's \
             regular projects (key - name):\n- ENG\n- OPS (default)\n(Project names couldn't \
             be fetched when the server started; if the user names a project you can't \
             match to a key, ask which key they mean.)\n{tail}"
        )
    );

    assert_eq!(
        instructions(&AppContext::not_set_up()),
        format!(
            "The jira_* tools can't reach Jira from this computer yet; each one will reply \
             with the following until it's fixed. {NOT_SET_UP}"
        )
    );
}
