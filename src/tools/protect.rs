//! The directories `jira_attach` never uploads from: sovran_jira's own
//! config directory, which holds the Jira API token. An agent talked into
//! "attaching" the token would hand the credential to everyone who can see
//! the issue, so the path is refused before the file is opened.
//!
//! [`check`] runs two tests on the file's canonical path, both before
//! anything is opened:
//!
//! - By path ([`inside`]): the file's canonical path against the
//!   directory's, by whole path components ([`Path::starts_with`]), never as
//!   strings, so a sibling like `~/.sovran/jira-other` is not inside
//!   `~/.sovran/jira`. Canonicalizing both sides means symlinks and `..` lead
//!   nowhere new: a link into the directory, a path through a link to it, and
//!   a config directory that is itself a link (or under one, like a linked
//!   `~/.sovran`) all resolve to the same real directory. On macOS,
//!   `canonicalize` (`realpath`) returns the case on disk, so on a
//!   case-insensitive volume `~/.Sovran/JIRA/token` resolves to
//!   `~/.sovran/jira/token`. When the directory can't be canonicalized, the
//!   path as configured is compared instead.
//! - By identity (Unix only): the device and inode of the file and each of
//!   its ancestors against those of the directory and of every entry in it,
//!   links followed. A path can name the same file without matching
//!   textually: macOS's `/System/Volumes/Data/Users/...` firmlink form,
//!   which `canonicalize` keeps, or a bind mount. An entry can be a link out
//!   of the directory, like a token kept in a dotfiles repository and linked
//!   in, whose real path is elsewhere; that file is refused, and so is
//!   everything under an entry that is (or links to) a directory. A hard link
//!   to an entry is the same inode, so it is refused too. Elsewhere only the
//!   path test runs.
//!
//! The identity test only stats; it costs one `stat` per ancestor and per
//! entry, and the directory holds two files. Its failure modes:
//! - A directory that doesn't exist (or a path under a file) protects
//!   nothing: it holds no token.
//! - A directory that exists but can't be stat'd or listed refuses every
//!   upload, saying why: its entries, and where they lead, can't be known.
//!   The real server reads its token from there first, so this only happens
//!   when the directory's permissions were changed to allow reading the
//!   token but not listing it.
//! - An entry whose target can't be stat'd (a dangling link, a link loop, a
//!   link into a directory this process can't search) is skipped. It names
//!   no file this process can reach through it, and the server couldn't
//!   read a token through it either, so every tool would be gated.
//!
//! Limits, knowingly left:
//! - Only the directory's own entries are followed. A link out of the
//!   directory placed deeper, inside a subdirectory, is not; sovran_jira
//!   makes no subdirectories.
//! - A copy of the token elsewhere is a different file, and isn't
//!   recognized. Neither is a token that is replaced after a hard link to
//!   the old one was made: the link then names the old token, not the
//!   current one.
//! - The path is checked, then opened by its canonical path. Something that
//!   swaps a directory on that path for a link in between could redirect
//!   the open; doing so takes the local access that could read the token
//!   directly.

use std::path::Path;

/// Why `resolved`, a canonical path (see [`std::fs::canonicalize`]), can't
/// be uploaded while `config_dir` is protected, or `None` when it can.
/// Only stats: nothing is opened or read.
pub(crate) fn check(resolved: &Path, config_dir: &Path) -> Option<String> {
    if inside(resolved, config_dir) {
        return Some(refusal(resolved, config_dir));
    }
    #[cfg(unix)]
    {
        identity::check(resolved, config_dir)
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Whether `resolved`, a canonical path, is `config_dir` or anything under
/// it, compared with `config_dir`'s canonical path and, when that can't be
/// had, with `config_dir` as given.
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

/// Why `resolved` won't be uploaded: it is `entry`, an entry of
/// `config_dir`, or under it, reached by another path.
#[cfg(unix)]
pub(crate) fn same_as(resolved: &Path, entry: &Path, config_dir: &Path) -> String {
    format!(
        "{} is {} (or inside it), reached by another path. That is in sovran_jira's \
         config directory ({}), which holds the Jira API token; files from there can't be \
         attached. Nothing was uploaded.",
        resolved.display(),
        entry.display(),
        config_dir.display()
    )
}

/// Why `resolved` won't be uploaded: `config_dir` exists but couldn't be
/// checked, for `err`.
#[cfg(unix)]
pub(crate) fn unchecked(resolved: &Path, config_dir: &Path, err: &std::io::Error) -> String {
    format!(
        "{} wasn't attached: sovran_jira's config directory ({}) holds the Jira API token, \
         and it can't be checked ({err}), so nothing can be attached until it can. Nothing \
         was uploaded.",
        resolved.display(),
        config_dir.display()
    )
}

#[cfg(unix)]
mod identity {
    use std::fs;
    use std::io::{self, ErrorKind};
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    /// A file's device and inode.
    type Id = (u64, u64);

    fn id(path: &Path) -> io::Result<Id> {
        fs::metadata(path).map(|metadata| (metadata.dev(), metadata.ino()))
    }

    /// Nothing there to protect.
    fn absent(err: &io::Error) -> bool {
        matches!(err.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
    }

    /// The identity half of [`super::check`].
    pub(super) fn check(resolved: &Path, config_dir: &Path) -> Option<String> {
        let dir = match id(config_dir) {
            Ok(dir) => dir,
            Err(err) if absent(&err) => return None,
            Err(err) => return Some(super::unchecked(resolved, config_dir, &err)),
        };
        // `resolved` and each directory above it; one that can't be stat'd
        // can't match anything.
        let ancestors: Vec<Id> = resolved
            .ancestors()
            .filter_map(|path| id(path).ok())
            .collect();
        if ancestors.contains(&dir) {
            return Some(super::refusal(resolved, config_dir));
        }
        let entries = match fs::read_dir(config_dir) {
            Ok(entries) => entries,
            Err(err) if absent(&err) => return None,
            Err(err) => return Some(super::unchecked(resolved, config_dir, &err)),
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry.path(),
                Err(err) => return Some(super::unchecked(resolved, config_dir, &err)),
            };
            if id(&entry).is_ok_and(|entry_id| ancestors.contains(&entry_id)) {
                return Some(super::same_as(resolved, &entry, config_dir));
            }
        }
        None
    }

    #[cfg(test)]
    mod tests {
        use super::id;
        use std::path::Path;

        /// The device is part of the identity: the temp directory and `/dev`
        /// (devfs on macOS, devtmpfs on Linux) are on different devices, so
        /// an identity that dropped the device would make them compare equal
        /// whenever their inode numbers did.
        #[test]
        fn test_the_identity_includes_the_device() {
            let temp = id(&std::env::temp_dir()).unwrap();
            let dev = id(Path::new("/dev")).unwrap();
            assert_ne!(temp.0, dev.0, "temp {temp:?}, /dev {dev:?}");
        }
    }
}
