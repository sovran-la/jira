//! A context reading from disk builds its client once and reuses it while the
//! site, email and token are unchanged, so calls share a connection pool.

use super::*;
use crate::config::test_dir::TestDir;
use crate::jira::fake::FakeJira;
use crate::jira::{Method, Request};
use crate::secret;
use serde_json::{Value, json};
use std::sync::{Arc, Barrier, Mutex};

/// Probes answered per built client; more than any test makes.
const PROBES: usize = 16;

/// A path no tool calls, answered with the build number.
const PROBE: &str = "/rest/api/3/probe";

/// Every (config, token) a context's connect hook was handed, in order.
type Connects = Arc<Mutex<Vec<(Config, String)>>>;

fn config() -> Config {
    Config {
        site: "https://acme.atlassian.net".into(),
        email: "you@acme.com".into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into(), "OPS".into()],
        download_dir: None,
    }
}

fn setup(name: &str) -> TestDir {
    let dir = TestDir::new(name);
    config().save(&dir.paths()).unwrap();
    secret::write(&dir.paths(), "s3cret").unwrap();
    dir
}

/// A context over `dir` whose nth connect returns a client that answers
/// `GET /probe` with `n`, so a session's client says which build it is.
fn counting(dir: &TestDir) -> (AppContext, Connects) {
    let connects = Connects::default();
    let seen = connects.clone();
    let context = AppContext::from_paths(Ok(dir.paths()), move |config, token| {
        let mut seen = seen.lock().unwrap();
        let fake = FakeJira::new();
        for _ in 0..PROBES {
            fake.on(Method::Get, PROBE).reply(200, json!(seen.len()));
        }
        seen.push((config.clone(), token.to_string()));
        fake.client()
    });
    (context, connects)
}

/// Which build the session's client came from.
fn build_of(context: &AppContext) -> u64 {
    let session = context.session().expect("ready");
    let n: Value = session
        .client
        .json("probing", &Request::get(PROBE))
        .unwrap();
    n.as_u64().unwrap()
}

fn tokens(connects: &Connects) -> Vec<String> {
    connects
        .lock()
        .unwrap()
        .iter()
        .map(|(_, t)| t.clone())
        .collect()
}

#[test]
fn test_unchanged_files_connect_once() {
    let dir = setup("reuse-unchanged");
    let (context, connects) = counting(&dir);
    assert_eq!(build_of(&context), 0);
    assert_eq!(build_of(&context), 0);
    assert_eq!(build_of(&context), 0);
    assert_eq!(
        *connects.lock().unwrap(),
        [(config(), "s3cret".to_string())]
    );
}

#[test]
fn test_a_new_token_connects_again_with_it() {
    let dir = setup("reuse-token");
    let (context, connects) = counting(&dir);
    assert_eq!(build_of(&context), 0);

    secret::write(&dir.paths(), "n3w").unwrap();
    assert_eq!(build_of(&context), 1);
    assert_eq!(build_of(&context), 1);
    assert_eq!(tokens(&connects), ["s3cret", "n3w"]);
}

#[test]
fn test_a_new_site_or_email_connects_again() {
    let dir = setup("reuse-site-email");
    let (context, connects) = counting(&dir);
    assert_eq!(build_of(&context), 0);

    let moved = Config {
        site: "https://other.atlassian.net".into(),
        ..config()
    };
    moved.save(&dir.paths()).unwrap();
    assert_eq!(build_of(&context), 1);
    assert_eq!(build_of(&context), 1);

    let renamed = Config {
        email: "else@acme.com".into(),
        ..moved.clone()
    };
    renamed.save(&dir.paths()).unwrap();
    assert_eq!(build_of(&context), 2);
    assert_eq!(build_of(&context), 2);

    let seen: Vec<Config> = connects
        .lock()
        .unwrap()
        .iter()
        .map(|(c, _)| c.clone())
        .collect();
    assert_eq!(seen, [config(), moved, renamed]);
}

/// The projects don't go into the client, so changing them keeps it; the
/// session still carries the new ones.
#[test]
fn test_new_projects_keep_the_client_and_reach_the_session() {
    let dir = setup("reuse-projects");
    let (context, connects) = counting(&dir);
    assert_eq!(build_of(&context), 0);

    let projects = Config {
        default_project: "OPS".into(),
        projects: vec!["OPS".into()],
        ..config()
    };
    projects.save(&dir.paths()).unwrap();
    assert_eq!(build_of(&context), 0);
    assert_eq!(context.session().unwrap().config, projects);
    assert_eq!(connects.lock().unwrap().len(), 1);
}

/// A gated call between two ready ones doesn't drop the client: the same
/// token written back reuses it, and the gate itself never connects.
#[test]
fn test_a_gated_call_keeps_the_client_for_the_same_setup() {
    let dir = setup("reuse-gated");
    let (context, connects) = counting(&dir);
    assert_eq!(build_of(&context), 0);

    std::fs::remove_file(dir.paths().token_file()).unwrap();
    assert_eq!(
        context.session().err().as_deref(),
        Some(crate::tools::gate::NOT_SET_UP)
    );

    secret::write(&dir.paths(), "s3cret").unwrap();
    assert_eq!(build_of(&context), 0);
    assert_eq!(connects.lock().unwrap().len(), 1);
}

/// Going back to an earlier token is a change from the last one built, so it
/// connects again rather than keeping a history of clients.
#[test]
fn test_switching_back_connects_again() {
    let dir = setup("reuse-back");
    let (context, connects) = counting(&dir);
    assert_eq!(build_of(&context), 0);
    secret::write(&dir.paths(), "n3w").unwrap();
    assert_eq!(build_of(&context), 1);
    secret::write(&dir.paths(), "s3cret").unwrap();
    assert_eq!(build_of(&context), 2);
    assert_eq!(tokens(&connects), ["s3cret", "n3w", "s3cret"]);
}

/// Calls racing on a fresh context build one client between them.
#[test]
fn test_concurrent_calls_connect_once() {
    let dir = setup("reuse-race");
    let (context, connects) = counting(&dir);
    let threads = 8;
    let start = Barrier::new(threads);
    let builds: Vec<u64> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    build_of(&context)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(builds, vec![0; threads]);
    assert_eq!(connects.lock().unwrap().len(), 1);
}

/// A connect hook that panicked leaves the lock usable and nothing cached,
/// so the next call connects again and works.
#[test]
fn test_a_panicking_connect_does_not_wedge_the_context() {
    let dir = setup("reuse-panic");
    let calls = Arc::new(Mutex::new(0));
    let seen = calls.clone();
    let fake = FakeJira::new();
    fake.on(Method::Get, PROBE).reply(200, json!(1));
    let client = fake.client();
    let context = AppContext::from_paths(Ok(dir.paths()), move |_, _| {
        let mut calls = seen.lock().unwrap();
        *calls += 1;
        if *calls == 1 {
            drop(calls);
            panic!("first connect fails");
        }
        client.clone()
    });

    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| context.session()));
    assert!(first.is_err());
    assert_eq!(build_of(&context), 1);
    assert_eq!(*calls.lock().unwrap(), 2);
}

/// `serve` sends the startup lookup through its own context, bounded by
/// [`STARTUP_TIMEOUT`]; that client must never be the one tool calls reuse.
/// Each context keeps its own client.
#[test]
fn test_contexts_do_not_share_clients() {
    let dir = setup("reuse-separate");
    let (startup, startup_connects) = counting(&dir);
    let (calls, call_connects) = counting(&dir);
    assert_eq!(build_of(&startup), 0);
    assert_eq!(build_of(&calls), 0);
    assert_eq!(startup_connects.lock().unwrap().len(), 1);
    assert_eq!(call_connects.lock().unwrap().len(), 1);
}
