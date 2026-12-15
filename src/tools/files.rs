//! Local files for the attachment tools: a safe name for what Jira calls a
//! file, a place for it that never overwrites, and a sink that stops a
//! download at its size limit.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The name used when nothing usable is left of Jira's.
pub const FALLBACK_NAME: &str = "attachment";

/// Longest name kept, in characters; file systems allow 255 bytes.
pub const MAX_NAME: usize = 200;

/// How many ` (n)` suffixes are tried before giving up.
pub const MAX_SUFFIX: u32 = 1000;

/// `name` reduced to something that can only name a file directly inside
/// the folder it is joined to: its last path component (after `/` or `\`),
/// with every character outside `[A-Za-z0-9._ -]` replaced by `_`, leading
/// and trailing spaces dropped, and cut to [`MAX_NAME`] keeping a short
/// extension. A result that is empty or only dots (`.`, `..`) becomes
/// [`FALLBACK_NAME`].
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let replaced: String = last
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ' ' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = replaced.trim_matches(' ');
    if trimmed.chars().all(|c| c == '.') {
        return FALLBACK_NAME.to_string();
    }
    shorten(trimmed)
}

/// `name` cut to [`MAX_NAME`] characters, keeping an extension of up to 16.
fn shorten(name: &str) -> String {
    if name.chars().count() <= MAX_NAME {
        return name.to_string();
    }
    let extension = name
        .rfind('.')
        .filter(|&dot| dot > 0 && name.len() - dot <= 16)
        .map_or("", |dot| &name[dot..]);
    let keep = MAX_NAME - extension.chars().count();
    let stem: String = name.chars().take(keep).collect();
    format!("{}{extension}", stem.trim_end_matches(' '))
}

/// The `n`th candidate for `name`: itself, then `report (2).pdf`,
/// `report (3).pdf`, ... (`.env (2)` for a name that is all extension).
pub fn numbered(name: &str, n: u32) -> String {
    if n <= 1 {
        return name.to_string();
    }
    match name.rfind('.').filter(|&dot| dot > 0) {
        Some(dot) => format!("{} ({n}){}", &name[..dot], &name[dot..]),
        None => format!("{name} ({n})"),
    }
}

/// A new, empty temporary file in `dir`, named so nobody mistakes it for a
/// finished download, and opened for writing.
pub fn temporary(dir: &Path, name: &str) -> io::Result<(PathBuf, File)> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!(".{name}.{}-{n}.part", std::process::id()));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    Ok((path, file))
}

/// Give the finished `temp` its name in `dir`: `name`, or the first free
/// [`numbered`] one, never replacing a file that is there. Claimed with a
/// hard link, which fails rather than overwrite; where links aren't
/// supported, with an exclusive create and a copy. `temp` is removed either
/// way. Returns the path written.
pub fn place(temp: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    let result = claim(temp, dir, name);
    let _ = std::fs::remove_file(temp);
    result
}

fn claim(temp: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    for n in 1..=MAX_SUFFIX {
        let candidate = dir.join(numbered(name, n));
        match std::fs::hard_link(temp, &candidate) {
            Ok(()) => return Ok(candidate),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => {}
        }
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut file) => {
                let copied =
                    io::copy(&mut File::open(temp)?, &mut file).and_then(|_| file.sync_all());
                if let Err(err) = copied {
                    drop(file);
                    let _ = std::fs::remove_file(&candidate);
                    return Err(err);
                }
                return Ok(candidate);
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::other(format!(
        "{MAX_SUFFIX} files named like {name} are already there"
    )))
}

/// A sink that takes at most `limit` bytes. A write that would pass it is
/// refused whole and noted, as is any write `inner` refuses, so the caller
/// can tell the limit, the disk and the network apart.
pub struct Capped<W> {
    inner: W,
    limit: u64,
    written: u64,
    over: bool,
    failed: Option<io::Error>,
}

impl<W: Write> Capped<W> {
    pub fn new(inner: W, limit: u64) -> Self {
        Self {
            inner,
            limit,
            written: 0,
            over: false,
            failed: None,
        }
    }

    /// Bytes taken so far.
    pub fn written(&self) -> u64 {
        self.written
    }

    /// Whether a write was refused for passing the limit.
    pub fn over(&self) -> bool {
        self.over
    }

    /// The error `inner` gave, if it refused a write.
    pub fn failed(&self) -> Option<&io::Error> {
        self.failed.as_ref()
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}

impl<W: Write> Write for Capped<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.written + buf.len() as u64 > self.limit {
            self.over = true;
            return Err(io::Error::other("the download passed its size limit"));
        }
        if let Err(err) = self.inner.write_all(buf) {
            let message = err.to_string();
            self.failed = Some(err);
            return Err(io::Error::other(message));
        }
        self.written += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
