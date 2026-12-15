//! `multipart/form-data` for one file, the shape Jira's attachment upload
//! takes: a single part named `file`. `ureq` has no encoder of its own, and
//! one part is a dozen lines.

use super::transport::FilePart;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod tests;

/// The `Content-Type` value and the body for `file`.
pub fn encode(file: &FilePart) -> (String, Vec<u8>) {
    let boundary = boundary_for(&file.bytes);
    let mut body = Vec::with_capacity(file.bytes.len() + 256);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; \
             filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
            quoted(&file.file_name)
        )
        .as_bytes(),
    );
    body.extend_from_slice(&file.bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// A boundary that doesn't occur in `bytes`, which the format requires.
fn boundary_for(bytes: &[u8]) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    loop {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let boundary = format!("sovran-jira-{nanos:x}-{}-{n}", std::process::id());
        if !contains(bytes, boundary.as_bytes()) {
            return boundary;
        }
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// `name` safe inside the header's quotes: `"`, CR and LF percent-encoded,
/// as HTML forms send them (RFC 7578 section 4.2), so a file name can't end
/// the parameter or the header line.
fn quoted(name: &str) -> String {
    name.replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}
