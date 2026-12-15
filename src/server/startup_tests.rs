//! The startup name lookup gives up after [`STARTUP_TIMEOUT`], not the
//! regular call timeouts, against a site that accepts the connection and
//! never answers (the firewall case). Local only: a stub on 127.0.0.1.

use super::*;
use crate::config::test_dir::TestDir;
use crate::jira::{CALL_TIMEOUT, CONNECT_TIMEOUT};
use crate::secret;
use std::io::Read;
use std::net::TcpListener;
use std::time::Instant;

/// Slack for scheduling on a loaded CI machine; far below the regular
/// timeouts, so a lookup that used them can't pass.
const SLACK: Duration = Duration::from_secs(3);

#[test]
fn test_startup_timeout_is_shorter_than_the_regular_ones() {
    assert_eq!(STARTUP_TIMEOUT, Duration::from_secs(3));
    assert!(STARTUP_TIMEOUT + SLACK < CONNECT_TIMEOUT);
    assert!(STARTUP_TIMEOUT + SLACK < CALL_TIMEOUT);
}

#[test]
fn test_a_stalled_site_falls_back_to_keys_within_the_startup_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}", listener.local_addr().unwrap());
    let stall = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        // Never answer; return once the client gives up and hangs up.
        let mut sink = Vec::new();
        let _ = stream.read_to_end(&mut sink);
    });

    let dir = TestDir::new("startup-stalled");
    let paths = dir.paths();
    Config {
        site,
        email: "you@acme.com".into(),
        default_project: "ENG".into(),
        projects: vec!["ENG".into(), "OPS".into()],
        download_dir: None,
    }
    .save(&paths)
    .unwrap();
    secret::write(&paths, "t").unwrap();

    let started = Instant::now();
    let text = startup_instructions(Ok(paths));
    let took = started.elapsed();

    assert!(text.contains("- ENG (default)\n- OPS\n"), "{text}");
    assert!(text.contains("Project names couldn't be fetched"), "{text}");
    assert!(
        took >= STARTUP_TIMEOUT - Duration::from_millis(100),
        "gave up before the timeout, so the stall wasn't what ended it: {took:?}"
    );
    assert!(
        took < STARTUP_TIMEOUT + SLACK,
        "the startup lookup waited {took:?}"
    );
    stall.join().unwrap();
}

#[test]
fn test_startup_instructions_without_a_setup_send_nothing() {
    let dir = TestDir::new("startup-empty");
    let text = startup_instructions(Ok(dir.paths()));
    assert!(text.contains(crate::tools::gate::NOT_SET_UP), "{text}");
}

/// What `serve` tells its context the instructions described: nothing when
/// they say it isn't set up.
#[test]
fn test_startup_without_a_setup_described_nothing() {
    let dir = TestDir::new("startup-described-empty");
    let (text, described) = startup(Ok(dir.paths()));
    assert!(text.contains(crate::tools::gate::NOT_SET_UP), "{text}");
    assert_eq!(described, None);
    assert_eq!(text, startup_instructions(Ok(dir.paths())));
}

/// The setup the instructions listed, from the same read. The site refuses
/// connections, so the names fall back to keys at once.
#[test]
fn test_startup_with_a_setup_described_it() {
    let site = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    let dir = TestDir::new("startup-described");
    let paths = dir.paths();
    let config = Config {
        site,
        email: "you@acme.com".into(),
        default_project: "OPS".into(),
        projects: vec!["ENG".into(), "OPS".into()],
        download_dir: None,
    };
    config.save(&paths).unwrap();
    secret::write(&paths, "t").unwrap();

    let (text, described) = startup(Ok(paths));
    assert!(text.contains("- ENG\n- OPS (default)\n"), "{text}");
    assert_eq!(described, Some(Described::of(&config)));
}
