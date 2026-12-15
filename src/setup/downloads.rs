//! The step after the projects: where `jira_attachment` saves downloads.
//! Asked once, stored in the config as an absolute path, and checked here
//! by creating the folder and writing to it. What the check created is
//! removed again; the folder is made for good only when the recap's yes
//! saves the config, so a declined install still changes nothing.

use super::prompt::{Prompt, Stop};
use crate::config::{default_download_dir, missing_dirs, remove_empty_dirs};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Ask where downloads go. Enter keeps `current` (a previous install's
/// choice) or, without one, takes `~/Downloads/sovran_jira`. `~` and `~/...`
/// expand to `home`; anything else must be absolute. A folder that can't be
/// created or written to is said so, and asked again.
pub fn ask(prompt: &mut Prompt<'_>, home: &Path, current: Option<&str>) -> Result<PathBuf, Stop> {
    let mut suggested = Some(
        current
            .map(PathBuf::from)
            .unwrap_or_else(|| default_download_dir(home)),
    );
    loop {
        let shown = suggested.as_ref().map(|dir| dir.display().to_string());
        let answer = prompt.line(
            "Where should downloaded attachments go? A folder",
            shown.as_deref(),
        )?;
        let Some(dir) = absolute(&answer, home) else {
            prompt.say(format!(
                "\"{answer}\" isn't a full path. Give one starting with / or ~, like ~/Downloads/sovran_jira."
            ))?;
            continue;
        };
        match check(&dir) {
            Ok(()) => return Ok(dir),
            Err(err) => {
                prompt.say(format!(
                    "Can't use {} for downloads: {err}. Choose another folder.",
                    dir.display()
                ))?;
                // What was offered just failed; offering it again would loop.
                suggested = None;
            }
        }
    }
}

/// `answer` as an absolute path: `~` and `~/rest` under `home`, `.` and
/// `..` worked out and trailing slashes dropped. `None` when it's relative.
pub fn absolute(answer: &str, home: &Path) -> Option<PathBuf> {
    let path = if answer == "~" {
        home.to_path_buf()
    } else if let Some(rest) = answer.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(answer)
    };
    if !path.is_absolute() {
        return None;
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            other => clean.push(other),
        }
    }
    Some(clean)
}

/// Create `dir` if needed and write a file in it, then undo whatever this
/// created. `Ok` means the save can create and use it.
pub fn check(dir: &Path) -> io::Result<()> {
    let created = missing_dirs(dir);
    let result = std::fs::create_dir_all(dir).and_then(|()| probe(dir));
    remove_empty_dirs(&created);
    result
}

/// Write and remove a uniquely named empty file in `dir`.
fn probe(dir: &Path) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    if !dir.is_dir() {
        return Err(io::Error::other("it isn't a folder"));
    }
    let path = dir.join(format!(".sovran_jira-check-{}-{n}", std::process::id()));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    std::fs::remove_file(&path)
}
