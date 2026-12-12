//! The API token file, `~/.sovran/jira/token`: written `0600` in a `0700`
//! directory through a temp file and a rename, deleted on request, and refused
//! on read when group- or world-readable, the way `ssh` refuses a loose key.
//!
//! No OS keychain; see "Config" in `docs/plans/v1.md` for why.

use crate::config::{Paths, ensure_dir, remove_if_present, write_atomic};
use std::fmt;
use std::io;
use std::path::PathBuf;

#[cfg(test)]
mod tests;

/// The token file's mode. The directory around it is `0700`.
pub const TOKEN_MODE: u32 = 0o600;

/// Read the token from `<dir>/token`, trimmed of surrounding whitespace (an
/// editor's trailing newline, say). `Ok(None)` when the file doesn't exist.
///
/// Refused when the file grants any group or other permission: the error
/// names the file and the `chmod 600` that fixes it.
pub fn read(paths: &Paths) -> Result<Option<String>, SecretError> {
    let path = paths.token_file();
    let metadata = match std::fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(SecretError::Io { path, source }),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = metadata.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(SecretError::TooOpen { path, mode });
        }
    }
    #[cfg(not(unix))]
    let _ = metadata;
    let text = std::fs::read_to_string(&path).map_err(|source| SecretError::Io {
        path: path.clone(),
        source,
    })?;
    let token = text.trim();
    if token.is_empty() {
        return Err(SecretError::Empty { path });
    }
    Ok(Some(token.to_string()))
}

/// Write `token` to `<dir>/token`, mode `0600`, creating the directory `0700`
/// (or tightening an existing one to `0700`). The temp file is `0600` from
/// the moment it exists, so the token is never readable by anyone else.
/// Surrounding whitespace is trimmed; an empty token is refused.
pub fn write(paths: &Paths, token: &str) -> Result<(), SecretError> {
    let path = paths.token_file();
    let token = token.trim();
    if token.is_empty() {
        return Err(SecretError::Empty { path });
    }
    ensure_dir(paths.dir()).map_err(|source| SecretError::Io {
        path: paths.dir().to_path_buf(),
        source,
    })?;
    write_atomic(&path, token.as_bytes(), TOKEN_MODE)
        .map_err(|source| SecretError::Io { path, source })
}

/// Remove `<dir>/token`. Deleting a missing file is not an error.
pub fn delete(paths: &Paths) -> Result<(), SecretError> {
    let path = paths.token_file();
    remove_if_present(&path).map_err(|source| SecretError::Io { path, source })
}

/// Why the token couldn't be read, written or deleted.
#[derive(Debug)]
pub enum SecretError {
    /// Reading, writing or deleting `path` failed.
    Io { path: PathBuf, source: io::Error },
    /// `path` grants group or other permissions (`mode` is the low 9 bits).
    TooOpen { path: PathBuf, mode: u32 },
    /// `path` holds nothing but whitespace, or an empty token was given.
    Empty { path: PathBuf },
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::TooOpen { path, mode } => {
                let path = path.display();
                write!(
                    f,
                    "{path} is accessible by other users (mode {mode:04o}), so the API token \
                     in it was not used; run `chmod 600 {path}` and try again"
                )
            }
            Self::Empty { path } => write!(
                f,
                "{} has no API token in it; rerun `sovran_jira install` to replace it",
                path.display()
            ),
        }
    }
}

impl std::error::Error for SecretError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
