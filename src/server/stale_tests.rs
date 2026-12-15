//! A reply after the setup changes under a running server carries the
//! current project list, once per change, because the `instructions` sent at
//! start can't be resent.

use super::*;
use crate::config::test_dir::TestDir;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use crate::secret;
use crate::tools::CommentTool;
use crate::tools::gate::NOT_SET_UP;
use serde_json::{Value, json};
use sml_mcps::CallToolResult;

pub(super) const COMMENTED: &str =
    "Commented on ENG-1 (comment 5).\nhttps://acme.atlassian.net/browse/ENG-1";

pub(super) fn config() -> Config {
    Config {
        site: "https://acme.atlassian.net".into(),
        email: "you@acme.com".into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into(), "OPS".into()],
        download_dir: None,
    }
}

pub(super) fn install(dir: &TestDir, config: &Config, token: &str) {
    config.save(&dir.paths()).unwrap();
    secret::write(&dir.paths(), token).unwrap();
}

/// A context over `dir` whose every client is `fake`'s, told `described`
/// at start, as `serve` builds it.
pub(super) fn context(dir: &TestDir, fake: &FakeJira, described: Option<Described>) -> AppContext {
    let fake = fake.clone();
    AppContext::from_paths(Ok(dir.paths()), move |_, _| fake.client()).instructed(described)
}

pub(super) fn names_request(keys: &[&str]) -> Request {
    let mut request = Request::get("/rest/api/3/project/search");
    for key in keys {
        request = request.query("keys", *key);
    }
    request.query("maxResults", keys.len().to_string())
}

pub(super) fn expect_names(fake: &FakeJira, names: &[(&str, &str)]) {
    let values: Vec<Value> = names
        .iter()
        .map(|(key, name)| json!({"id": "1", "key": key, "name": name}))
        .collect();
    fake.on(Method::Get, "/rest/api/3/project/search")
        .reply(200, json!({"values": values}));
}

pub(super) fn expect_comment(fake: &FakeJira) {
    fake.on(Method::Post, "/rest/api/3/issue/ENG-1/comment")
        .reply(201, json!({"id": "5"}));
}

pub(super) fn comment(context: &AppContext) -> CallToolResult {
    CommentTool.call(json!({"key": "ENG-1", "body": "Hi"}), context)
}

/// Every text block of `result`, in order.
pub(super) fn texts(result: &CallToolResult) -> Vec<String> {
    let value = serde_json::to_value(result).unwrap();
    value["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|block| block["text"].as_str().unwrap().to_string())
        .collect()
}

pub(super) fn note(site: &str, list: &str, default: &str) -> String {
    format!(
        "Note: sovran_jira's setup changed after this server started, so its instructions \
         are out of date; use this instead. Jira Cloud at {site}. The user's regular \
         projects (key - name):\n{list}When the user names a project, use its key from this \
         list. A `project` argument left out means {default}."
    )
}

pub(super) fn project_searches(fake: &FakeJira) -> usize {
    fake.requests()
        .iter()
        .filter(|r| r.path == "/rest/api/3/project/search")
        .count()
}

#[test]
fn test_installed_after_a_gated_start_notes_the_projects_once() {
    let dir = TestDir::new("stale-installed");
    let fake = FakeJira::new();
    let context = context(&dir, &fake, None);

    let gated = comment(&context);
    assert_eq!(texts(&gated), [NOT_SET_UP]);
    assert!(fake.requests().is_empty());

    install(&dir, &config(), "s3cret");
    expect_comment(&fake);
    expect_names(&fake, &[("OPS", "Operations"), ("ENG", "Engineering")]);
    let first = comment(&context);
    assert!(!first.is_error);
    assert_eq!(
        texts(&first),
        [
            COMMENTED.to_string(),
            note(
                "https://acme.atlassian.net",
                "- ENG - Engineering (default)\n- OPS - Operations\n",
                "ENG"
            )
        ]
    );
    assert_eq!(fake.requests()[1], names_request(&["ENG", "OPS"]));

    expect_comment(&fake);
    assert_eq!(texts(&comment(&context)), [COMMENTED]);
    assert_eq!(project_searches(&fake), 1);
    fake.assert_done();
}

/// Each change notes once, and is then what the agent was told, so going
/// back to the startup setup is a change too.
#[test]
fn test_a_reinstall_with_other_projects_notes_again() {
    let dir = TestDir::new("stale-reinstall");
    install(&dir, &config(), "s3cret");
    let fake = FakeJira::new();
    let context = context(&dir, &fake, Some(Described::of(&config())));
    expect_comment(&fake);
    assert_eq!(texts(&comment(&context)), [COMMENTED]);

    let ops = Config {
        default_project: "OPS".into(),
        projects: vec!["OPS".into()],
        ..config()
    };
    install(&dir, &ops, "s3cret");
    expect_comment(&fake);
    expect_names(&fake, &[("OPS", "Operations")]);
    let list = "- OPS - Operations (default)\n";
    assert_eq!(
        texts(&comment(&context)),
        [
            COMMENTED.to_string(),
            note("https://acme.atlassian.net", list, "OPS")
        ]
    );
    expect_comment(&fake);
    assert_eq!(texts(&comment(&context)), [COMMENTED]);

    install(&dir, &config(), "s3cret");
    expect_comment(&fake);
    expect_names(&fake, &[("ENG", "Engineering"), ("OPS", "Operations")]);
    assert_eq!(comment(&context).content.len(), 2);
    assert_eq!(project_searches(&fake), 2);
    fake.assert_done();
}

/// The site, the default and the project list are what the instructions
/// show; a change to any one of them notes.
#[test]
fn test_each_listed_part_of_the_setup_notes_when_it_changes() {
    let changes = [
        Config {
            site: "https://other.atlassian.net".into(),
            ..config()
        },
        Config {
            default_project: "OPS".into(),
            ..config()
        },
        Config {
            projects: vec!["ENG".into(), "OPS".into(), "SDK".into()],
            ..config()
        },
        Config {
            projects: vec!["OPS".into(), "ENG".into()],
            ..config()
        },
    ];
    for changed in changes {
        let dir = TestDir::new("stale-each");
        install(&dir, &changed, "s3cret");
        let fake = FakeJira::new();
        let context = context(&dir, &fake, Some(Described::of(&config())));
        fake.on(Method::Post, "/rest/api/3/issue/ENG-1/comment")
            .reply(201, json!({"id": "5"}));
        expect_names(&fake, &[]);
        let reply = texts(&comment(&context));
        assert_eq!(reply.len(), 2, "{changed:?}: {reply:?}");
        assert!(reply[1].contains(&changed.site), "{reply:?}");
        assert!(
            reply[1].ends_with(&format!("left out means {}.", changed.default_project)),
            "{reply:?}"
        );
        fake.assert_done();
    }
}

#[test]
fn test_a_failed_name_lookup_lists_the_keys_alone() {
    let dir = TestDir::new("stale-no-names");
    install(&dir, &config(), "s3cret");
    let fake = FakeJira::new();
    let context = context(&dir, &fake, None);
    expect_comment(&fake);
    fake.on(Method::Get, "/rest/api/3/project/search")
        .reply(401, json!({}));
    let list = "- ENG (default)\n- OPS\n(Project names couldn't be fetched just now; if the \
                user names a project you can't match to a key, ask which key they mean.)\n";
    assert_eq!(
        texts(&comment(&context)),
        [
            COMMENTED.to_string(),
            note("https://acme.atlassian.net", list, "ENG")
        ]
    );
    // Given once, names or not: no lookup on every call.
    expect_comment(&fake);
    assert_eq!(texts(&comment(&context)), [COMMENTED]);
    fake.assert_done();
}

/// With `raw`, the reply's own block stays Jira's JSON; the note is its own.
#[test]
fn test_a_raw_reply_keeps_its_json_whole() {
    let dir = TestDir::new("stale-raw");
    install(&dir, &config(), "s3cret");
    let fake = FakeJira::new();
    let context = context(&dir, &fake, None);
    expect_comment(&fake);
    expect_names(&fake, &[]);
    let reply = CommentTool.call(json!({"key": "ENG-1", "body": "Hi", "raw": true}), &context);
    let texts = texts(&reply);
    assert_eq!(texts.len(), 2);
    let raw: Value = serde_json::from_str(&texts[0]).expect("JSON");
    assert_eq!(raw, json!({"id": "5"}));
    assert!(texts[1].starts_with("Note: "), "{}", texts[1]);
}
