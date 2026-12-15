//! A local folder for one live test's uploads and downloads, under the
//! system temp directory, removed when the test ends. The suite never reads
//! or writes local files anywhere else.

use super::run_id;
use std::path::{Path, PathBuf};

pub struct Scratch(PathBuf);

impl Scratch {
    /// Empty, named after the run and `test`, with every symlink in the
    /// path resolved (so replies naming a resolved path compare equal).
    pub fn new(test: &str) -> Self {
        let name: String = test
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let dir = std::env::temp_dir().join(format!("sovran_jira-live-{}-{name}", run_id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        Self(std::fs::canonicalize(&dir).expect("resolve scratch dir"))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Where `jira_attachment` downloads to.
    pub fn downloads(&self) -> PathBuf {
        self.0.join("downloads")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
