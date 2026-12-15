//! `jira_attach`: upload one local file to an issue. The path is checked
//! before anything is sent: absolute, resolved through symlinks, not in
//! sovran_jira's own config directory (see [`super::protect`]), a regular
//! file, and no larger than [`MAX_UPLOAD`]. The reply names the resolved
//! path, so the user sees exactly which file went.

use super::args::{self, schema};
use super::summary;
use super::{Failure, Outcome, run};
use crate::jira::attachments::Attachment;
use crate::jira::issues::parse;
use crate::jira::{FilePart, Method, Request};
use crate::server::{AppContext, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use sml_mcps::{CallToolResult, Result, Tool, ToolEnv};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const NAME: &str = "jira_attach";

/// The largest file uploaded: 25 MB. Jira's own limit is a site setting;
/// a smaller one shows up as Jira's error.
pub const MAX_UPLOAD: u64 = 25 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    key: String,
    path: String,
    raw: Option<bool>,
}

pub struct AttachTool;

impl Tool<AppContext> for AttachTool {
    fn name(&self) -> &str {
        NAME
    }

    fn description(&self) -> &str {
        "Attach a file from this computer to a Jira issue. Only attach a file the user \
         asked to attach, by a path they gave or agreed to; never pick one yourself. The \
         path must be absolute and name a regular file of at most 25 MB; symlinks are \
         followed, and the reply names the real file that was sent. Files in \
         sovran_jira's own config directory (it holds the API token) are refused, also \
         through links to them."
    }

    fn schema(&self) -> Value {
        schema(
            json!({
                "key": {"type": "string", "description": "The issue key, e.g. ENG-123."},
                "path": {
                    "type": "string",
                    "description": "Absolute path of the file to upload, e.g. \
                                    /Users/ada/Desktop/report.pdf."
                }
            }),
            &["key", "path"],
        )
    }

    fn execute(
        &self,
        args: Value,
        context: &mut AppContext,
        _env: &ToolEnv,
    ) -> Result<CallToolResult> {
        Ok(self.call(args, context))
    }
}

impl AttachTool {
    pub fn call(&self, args: Value, context: &AppContext) -> CallToolResult {
        let protected = context.protected_dirs();
        run(NAME, args, context, |session, args| {
            attach(session, &protected, args)
        })
    }
}

fn attach(session: &Session, protected: &[&Path], args: Args) -> Outcome {
    let key = args::issue_key("key", &args.key)?;
    let given = args::required("path", &args.path)?;
    let (resolved, bytes) = read_file(Path::new(given), protected)?;
    let file_name = resolved
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| super::files::FALLBACK_NAME.into());
    let action = format!("attaching {} to {key}", resolved.display());
    let size = bytes.len() as u64;
    let value: Value = session.client.json(
        &action,
        &Request::new(Method::Post, format!("/rest/api/3/issue/{key}/attachments"))
            .header("X-Atlassian-Token", "no-check")
            .file(FilePart { file_name, bytes }),
    )?;
    if args.raw.unwrap_or(false) {
        return Ok(summary::raw(&value));
    }
    let attached: Vec<Attachment> = parse(&action, &value)?;
    let what = match attached.as_slice() {
        [one] => summary::attachment_line(one),
        _ => summary::size(size),
    };
    let mut text = format!("Attached {} to {key}: {what}.", resolved.display());
    if Path::new(given) != resolved {
        text.push_str(&format!(" ({given} led to that file.)"));
    }
    Ok(text)
}

/// The file at `given`, checked, and its bytes: absolute, resolved through
/// every symlink first, in none of the `protected` directories, a regular
/// file, at most [`MAX_UPLOAD`]. The size is checked before reading, and
/// again while reading in case it grew.
pub(crate) fn read_file(
    given: &Path,
    protected: &[&Path],
) -> std::result::Result<(PathBuf, Vec<u8>), Failure> {
    let shown = given.display();
    if !given.is_absolute() {
        return Err(Failure::Message(format!(
            "`path` must be an absolute path, like /Users/ada/report.pdf; got {shown:?}"
        )));
    }
    let resolved = std::fs::canonicalize(given)
        .map_err(|err| Failure::Message(format!("Can't use {shown}: {err}")))?;
    if let Some(refusal) = protected
        .iter()
        .find_map(|dir| super::protect::check(&resolved, dir))
    {
        return Err(Failure::Message(refusal));
    }
    let at = resolved.display();
    let metadata = std::fs::metadata(&resolved)
        .map_err(|err| Failure::Message(format!("Can't use {at}: {err}")))?;
    if !metadata.is_file() {
        let what = if metadata.is_dir() {
            "a directory"
        } else {
            "not a regular file"
        };
        return Err(Failure::Message(format!(
            "{at} is {what}; only a regular file can be attached"
        )));
    }
    if metadata.len() > MAX_UPLOAD {
        return Err(Failure::Message(format!(
            "{at} is {}; sovran_jira attaches files of up to {}. Nothing was uploaded.",
            summary::size(metadata.len()),
            summary::size(MAX_UPLOAD)
        )));
    }
    let file = std::fs::File::open(&resolved)
        .map_err(|err| Failure::Message(format!("Can't read {at}: {err}")))?;
    let bytes = read_capped(file, MAX_UPLOAD, &resolved)?;
    Ok((resolved, bytes))
}

/// Everything `reader` holds, refused if that is more than `max` bytes. The
/// file at `at` was already checked to be no larger, so more means it grew
/// while being read; at most `max + 1` bytes are read to find that out.
pub(super) fn read_capped(
    reader: impl Read,
    max: u64,
    at: &Path,
) -> std::result::Result<Vec<u8>, Failure> {
    let at = at.display();
    let mut bytes = Vec::new();
    reader
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| Failure::Message(format!("Can't read {at}: {err}")))?;
    if bytes.len() as u64 > max {
        return Err(Failure::Message(format!(
            "{at} grew past {} while it was being read, the most sovran_jira \
             attaches. Nothing was uploaded.",
            summary::size(max)
        )));
    }
    Ok(bytes)
}
