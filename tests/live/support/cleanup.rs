//! [`Cleanup`]: deletes exactly the issues a test created, however the test
//! ends. Keys are recorded the moment a create reply names them; on drop
//! they are deleted newest first (children before their parents), with
//! `deleteSubtasks=true` so a sub-task can't block its parent's delete.

use sovran_jira::jira::{Client, ErrorKind, Request};
use std::sync::Mutex;

pub struct Cleanup {
    client: Client,
    keys: Mutex<Vec<String>>,
}

impl Cleanup {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            keys: Mutex::new(Vec::new()),
        }
    }

    /// Remember `key` for deletion. Call it before asserting anything else
    /// about the create, so a failed assertion still cleans up.
    pub fn record(&self, key: &str) {
        let mut keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        if !keys.iter().any(|k| k == key) {
            keys.push(key.to_string());
        }
    }

    /// The keys recorded so far, oldest first.
    pub fn keys(&self) -> Vec<String> {
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Delete every recorded key, newest first. A 404 counts as deleted (a
    /// parent's `deleteSubtasks` may already have taken it). Returns what
    /// failed, one message per key.
    fn delete_all(&self) -> Vec<String> {
        let keys = std::mem::take(&mut *self.keys.lock().unwrap_or_else(|e| e.into_inner()));
        keys.iter()
            .rev()
            .filter_map(|key| {
                let request = Request::delete(format!("/rest/api/3/issue/{key}"))
                    .query("deleteSubtasks", "true");
                match self
                    .client
                    .send_ignoring_body(&format!("deleting {key}"), &request)
                {
                    Ok(()) => None,
                    Err(err) if matches!(err.kind, ErrorKind::NotFound { .. }) => None,
                    Err(err) => Some(err.to_string()),
                }
            })
            .collect()
    }
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let failures = self.delete_all();
        if failures.is_empty() {
            return;
        }
        let message = format!("live cleanup failed:\n{}", failures.join("\n"));
        // A second panic while unwinding would abort and hide the first.
        if std::thread::panicking() {
            eprintln!("{message}");
        } else {
            panic!("{message}");
        }
    }
}
