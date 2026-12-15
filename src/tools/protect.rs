//! The directories `jira_attach` never uploads from: sovran_jira's own
//! config directory, which holds the Jira API token. An agent talked into
//! "attaching" the token would hand the credential to everyone who can see
//! the issue, so the path is refused before the file is opened.
//!
//! [`inside`] compares the file's canonical path with the directory's, by
//! whole path components ([`Path::starts_with`]), never as strings: a
//! sibling like `~/.sovran/jira-other` is not inside `~/.sovran/jira`.
//! Canonicalizing both sides means symlinks and `..` lead nowhere new: a
//! link into the directory, a path through a link to it, and a config
//! directory that is itself a link (or under one, like a linked
//! `~/.sovran`) all resolve to the same real directory. On macOS,
//! `canonicalize` (`realpath`) returns the case on disk, so on a
//! case-insensitive volume `~/.Sovran/JIRA/token` resolves to
//! `~/.sovran/jira/token` and is refused like it.
//!
//! When the directory can't be canonicalized (it doesn't exist, or can't be
//! searched), the path as configured is compared instead, so nothing that
//! names it literally gets through. A directory that doesn't exist holds no
//! token, so that comparison only matters for the unreadable case.
//!
//! Limits, knowingly left:
//! - A hard link to the token made outside the directory is a different
//!   path to the same file, and isn't recognized. Making one takes write
//!   access to the token's file system, which is already enough to read it.
//! - The path is checked, then opened by its canonical path. Something that
//!   swaps a directory on that path for a link in between could redirect
//!   the open; doing so again takes the local access that could read the
//!   token directly.

use std::path::Path;

/// Whether `resolved`, a canonical path (see [`std::fs::canonicalize`]), is
/// `config_dir` or anything under it, compared with `config_dir`'s
/// canonical path and, when that can't be had, with `config_dir` as given.
pub(crate) fn inside(resolved: &Path, config_dir: &Path) -> bool {
    match std::fs::canonicalize(config_dir) {
        Ok(real) => resolved.starts_with(real),
        Err(_) => resolved.starts_with(config_dir),
    }
}

/// Why `resolved` won't be uploaded: it is in `config_dir`.
pub(crate) fn refusal(resolved: &Path, config_dir: &Path) -> String {
    format!(
        "{} is in sovran_jira's config directory ({}), which holds the Jira API token; \
         files from there can't be attached. Nothing was uploaded.",
        resolved.display(),
        config_dir.display()
    )
}
