//! A scratch directory for tests that write config or token files: unique per
//! test, under the system temp directory, removed on drop. Nothing written
//! through it reaches the real `~/.sovran/jira`.

use super::Paths;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) struct TestDir {
    root: PathBuf,
}

impl TestDir {
    /// A fresh, empty directory named after `label`.
    pub(crate) fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("sovran_jira-{label}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create test dir");
        Self { root }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.root
    }

    /// [`Paths`] rooted at `<root>/state`, which does not exist yet, so tests
    /// see the directory being created.
    pub(crate) fn paths(&self) -> Paths {
        Paths::at(self.root.join("state"))
    }

    /// The names in `dir`, sorted, so a test can see a stray temp file.
    pub(crate) fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("list dir")
            .map(|entry| {
                entry
                    .expect("dir entry")
                    .file_name()
                    .to_string_lossy()
                    .into()
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
