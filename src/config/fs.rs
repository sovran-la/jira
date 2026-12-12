//! The file operations both [`crate::config`] and [`crate::secret`] write
//! through: a `0700` state directory, atomic replace with the mode set before
//! any bytes land, and idempotent delete.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(test)]
mod tests;

/// Create `dir` (and its parents) `0700` if missing. When `dir` itself already
/// exists with group or other bits set, tighten it to `0700`: it is this
/// program's own directory and holds the token, so a loose mode left by
/// someone's `mkdir` is a mistake worth fixing, not a choice worth keeping.
/// Parents that already exist are left alone.
pub(crate) fn ensure_dir(dir: &Path) -> io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir)?.permissions().mode();
        if mode & 0o077 != 0 {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}

/// `dir` and each of its ancestors that doesn't exist yet, deepest first:
/// what [`ensure_dir`] would create. An ancestor that can't be checked counts
/// as existing, so [`remove_empty_dirs`] never touches it.
pub(crate) fn missing_dirs(dir: &Path) -> Vec<PathBuf> {
    dir.ancestors()
        .take_while(|path| {
            !path.as_os_str().is_empty()
                && matches!(
                    std::fs::symlink_metadata(path),
                    Err(err) if err.kind() == io::ErrorKind::NotFound
                )
        })
        .map(Path::to_path_buf)
        .collect()
}

/// Remove each of `dirs`, in order, that is an empty directory. Anything
/// else (a directory with something in it, a file, one already gone) is left
/// as it is. Given [`missing_dirs`]'s list, this undoes what [`ensure_dir`]
/// created and nothing more.
pub(crate) fn remove_empty_dirs(dirs: &[PathBuf]) {
    for dir in dirs {
        // Fails, harmlessly, unless `dir` is an empty directory.
        let _ = std::fs::remove_dir(dir);
    }
}

/// Replace `path` with `bytes` through a temp file in the same directory and a
/// rename. The temp file is created exclusively with `mode`, and its mode is
/// set again (past the umask) before a single byte is written, so the content
/// is never readable by anyone else, even briefly. On any failure the temp
/// file is removed and `path` is left as it was.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let temp = temp_path(path)?;
    let result = write_then_rename(&temp, path, bytes, mode);
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn write_then_rename(temp: &Path, path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(mode);
    }
    let mut file = options.open(temp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(temp, path)
}

/// `.<name>.tmp.<pid>.<n>` next to `path`: same directory, so the rename never
/// crosses a filesystem, and unique per process and call.
fn temp_path(path: &Path) -> io::Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no file name", path.display()),
        )
    })?;
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = format!(".{}.tmp.{}.{n}", name.to_string_lossy(), std::process::id());
    Ok(path.with_file_name(temp))
}

/// Remove `path`; a file that is already gone counts as removed.
pub(crate) fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
