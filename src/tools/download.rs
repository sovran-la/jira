//! `jira_attachment`'s download: into `<download_dir>/<KEY>/<file name>`,
//! streamed through a temporary file that is only given its name once the
//! whole file has arrived, and removed on any failure, so a partial download
//! never looks like a finished one.

use super::files::{Capped, place, safe_name, temporary};
use super::summary;
use super::{Failure, Outcome};
use crate::jira::Request;
use crate::jira::attachments::Attachment;
use crate::server::Session;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

/// The largest file downloaded: 100 MB.
pub const MAX_DOWNLOAD: u64 = 100 * 1024 * 1024;

/// Where and how much [`download`] writes.
pub(crate) struct Limits<'a> {
    /// The most written; [`MAX_DOWNLOAD`] outside tests.
    pub max: u64,
    /// The home directory the default folder is under; `$HOME` when `None`.
    pub home: Option<&'a Path>,
}

/// Download `attachment` of issue `key` into the configured folder.
pub(crate) fn download(
    session: &Session,
    key: &str,
    attachment: &Attachment,
    limits: Limits,
) -> Outcome {
    let limit = limits.max;
    let name = safe_name(&attachment.filename);
    let shown = &attachment.filename;
    if let Some(size) = attachment.size.filter(|&size| size > limit) {
        return Err(too_big(shown, Some(size), limit));
    }
    let base = folder(session, limits.home)?;
    let dir = base.join(safe_name(key));
    std::fs::create_dir_all(&dir).map_err(|err| {
        Failure::Message(format!(
            "Couldn't create the download folder {}: {err}",
            dir.display()
        ))
    })?;
    let (temp, file) = temporary(&dir, &name).map_err(|err| write_failed(&dir, &err))?;
    let mut sink = Capped::new(BufWriter::new(file), limit);
    let request = Request::get(format!("/rest/api/3/attachment/content/{}", attachment.id));
    let result = session.client.download(
        &format!("downloading {shown} from {key}"),
        &request,
        &mut sink,
    );
    let finished = match result {
        Ok(_) => finish(sink, attachment, &dir),
        Err(_) if sink.over() => Err(too_big(shown, None, limit)),
        Err(_) if sink.failed().is_some() => {
            Err(write_failed(&dir, sink.failed().expect("checked")))
        }
        Err(err) => Err(err.into()),
    };
    if let Err(failure) = finished {
        let _ = std::fs::remove_file(&temp);
        return Err(failure);
    }
    let path = place(&temp, &dir, &name).map_err(|err| write_failed(&dir, &err))?;
    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
    Ok(format!(
        "Downloaded {shown} ({}) from {key} to {}",
        summary::size(size),
        path.display()
    ))
}

/// Flush and sync what arrived, and check it is all of it: fewer bytes
/// than Jira lists is a download that stopped early.
fn finish(
    sink: Capped<BufWriter<std::fs::File>>,
    attachment: &Attachment,
    dir: &Path,
) -> Result<(), Failure> {
    let written = sink.written();
    let file = sink
        .into_inner()
        .into_inner()
        .map_err(|err| write_failed(dir, err.error()))?;
    file.sync_all().map_err(|err| write_failed(dir, &err))?;
    match attachment.size {
        Some(size) if size != written => Err(Failure::Message(format!(
            "The download of {} stopped at {written} of {size} bytes, so it was removed. \
             Try again.",
            attachment.filename
        ))),
        _ => Ok(()),
    }
}

/// The configured folder. Tests must never reach the real default under
/// `$HOME`, so under test a config without `download_dir` must come with a
/// home to put the default in.
fn folder(session: &Session, home: Option<&Path>) -> Result<PathBuf, Failure> {
    #[cfg(test)]
    assert!(
        session.config.download_dir.is_some() || home.is_some(),
        "a test downloaded without a download_dir or a test home"
    );
    let home = match home {
        Some(home) => Some(home.to_path_buf()),
        None => crate::config::home().ok(),
    };
    Ok(session.config.download_dir(home.as_deref())?)
}

/// `size` is what Jira lists, or `None` when the download itself passed
/// the limit.
fn too_big(name: &str, size: Option<u64>, limit: u64) -> Failure {
    let size = match size {
        Some(size) => summary::size(size),
        None => format!("larger than {}", summary::size(limit)),
    };
    Failure::Message(format!(
        "{name} is {size}; sovran_jira downloads files of up to {}. Nothing was kept; \
         open it in Jira instead.",
        summary::size(limit)
    ))
}

fn write_failed(dir: &Path, err: &std::io::Error) -> Failure {
    Failure::Message(format!(
        "Couldn't write the download in {}: {err}. Nothing was kept.",
        dir.display()
    ))
}
