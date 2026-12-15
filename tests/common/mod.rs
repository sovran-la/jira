//! Running `sovran_jira serve` from integration tests without ever hanging
//! CI: every read has a deadline, and the child is killed and reaped however
//! the test ends, panics included.

#![allow(dead_code)] // Each test binary uses its own subset.

pub mod session;
pub mod stub;

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub const BIN: &str = env!("CARGO_BIN_EXE_sovran_jira");

/// The longest any one step (a reply, the exit) may take.
pub const DEADLINE: Duration = Duration::from_secs(20);

/// An empty directory removed on drop, unique to this process and `tag`.
pub struct TempHome(pub PathBuf);

impl TempHome {
    pub fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sovran_jira-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp home");
        Self(dir)
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Kills and reaps the child however the test ends, panics included.
pub struct Reaper(pub Child);

impl Drop for Reaper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `serve` running with `HOME` set to a test directory, its stdout read
/// line by line on a thread so every read can have a deadline.
pub struct Serve {
    child: Reaper,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Serve {
    pub fn start(home: &Path) -> Self {
        let mut child = Reaper(
            Command::new(BIN)
                .arg("serve")
                .env("HOME", home)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .expect("spawn serve"),
        );
        let stdin = child.0.stdin.take();
        let stdout = child.0.stdout.take().expect("stdout");
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            lines,
        }
    }

    /// Write one JSON-RPC message as a line.
    pub fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().expect("stdin is still open");
        writeln!(stdin, "{message}").expect("write to serve");
        stdin.flush().expect("flush");
    }

    /// Close stdin: the client hanging up.
    pub fn hang_up(&mut self) {
        self.stdin = None;
    }

    /// The next line of output, within [`DEADLINE`].
    pub fn next_line(&self) -> String {
        match self.lines.recv_timeout(DEADLINE) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => panic!("serve wrote nothing within {DEADLINE:?}"),
            Err(RecvTimeoutError::Disconnected) => panic!("serve closed stdout early"),
        }
    }

    /// The next line, parsed as JSON.
    pub fn next_json(&self) -> Value {
        let line = self.next_line();
        serde_json::from_str(&line).unwrap_or_else(|err| panic!("not JSON ({err}): {line}"))
    }

    /// Every line until stdout closes, within [`DEADLINE`] in total.
    pub fn rest(&self) -> Vec<String> {
        let end = Instant::now() + DEADLINE;
        let mut lines = Vec::new();
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(line) => lines.push(line),
                Err(RecvTimeoutError::Disconnected) => return lines,
                Err(RecvTimeoutError::Timeout) => {
                    panic!("serve didn't close stdout within {DEADLINE:?}; got {lines:?}")
                }
            }
        }
    }

    /// Wait for the exit, within [`DEADLINE`].
    pub fn wait(&mut self) -> ExitStatus {
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.0.try_wait().expect("poll serve") {
                return status;
            }
            assert!(
                started.elapsed() < DEADLINE,
                "serve didn't exit within {DEADLINE:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
