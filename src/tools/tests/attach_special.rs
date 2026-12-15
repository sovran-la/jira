//! `jira_attach` refuses FIFOs and sockets from their metadata, before
//! anything opens them: opening a FIFO with no writer blocks, which would
//! hang the server. Each check runs on its own thread under a timeout, so a
//! regression fails the test rather than hanging the suite.
#![cfg(unix)]

use crate::config::test_dir::TestDir;
use crate::tools::Failure;
use crate::tools::attach::read_file;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

/// Long enough for a metadata check on any machine; a blocked open never
/// returns at all.
const GUARD: Duration = Duration::from_secs(10);

/// `read_file(path)`'s refusal, or a failure if it hangs or accepts.
fn refusal(path: &Path) -> String {
    let (sender, receiver) = mpsc::channel();
    let owned: PathBuf = path.to_path_buf();
    std::thread::spawn(move || {
        let _ = sender.send(read_file(&owned, &[]).map(|(resolved, _)| resolved));
    });
    match receiver.recv_timeout(GUARD) {
        Ok(Err(Failure::Message(message))) => message,
        Ok(other) => panic!("{} was not refused: {other:?}", path.display()),
        Err(_) => panic!("reading {} blocked instead of refusing it", path.display()),
    }
}

fn mkfifo(path: &Path) {
    let status = Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("run mkfifo");
    assert!(status.success(), "mkfifo {}: {status}", path.display());
}

/// `dir` with every symlink resolved (macOS's temp dir is behind one), so
/// the messages name the same path the check reports.
fn real(dir: &TestDir) -> PathBuf {
    std::fs::canonicalize(dir.path()).unwrap()
}

fn not_regular(path: &Path) -> String {
    format!(
        "{} is not a regular file; only a regular file can be attached",
        path.display()
    )
}

#[test]
fn test_a_fifo_is_refused_without_being_opened() {
    let dir = TestDir::new("fifo");
    let fifo = real(&dir).join("pipe");
    mkfifo(&fifo);
    assert_eq!(refusal(&fifo), not_regular(&fifo));
}

#[test]
fn test_a_symlink_to_a_fifo_is_refused_as_the_fifo() {
    let dir = TestDir::new("fifo-link");
    let fifo = real(&dir).join("pipe");
    let link = real(&dir).join("link");
    mkfifo(&fifo);
    std::os::unix::fs::symlink(&fifo, &link).unwrap();
    assert_eq!(refusal(&link), not_regular(&fifo));
}

#[test]
fn test_a_unix_socket_is_refused() {
    let dir = TestDir::new("sock");
    let socket = real(&dir).join("s");
    let _listener = UnixListener::bind(&socket).unwrap();
    assert_eq!(refusal(&socket), not_regular(&socket));
}
