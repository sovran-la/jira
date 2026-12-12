//! `uninstall`'s own part, after the harness has removed the client entries:
//! offer to delete the config and the token file.

use crate::config::{Config, Paths};
use crate::secret;
use std::io::{self, BufRead, Write};

/// Offer to delete the config and token, if either exists.
///
/// Only asked when `interactive` (stdin is a terminal); otherwise, and on a
/// no or end of input, both are left and their location is printed. The
/// answer defaults to no: deleting the token means making a new one.
pub fn cleanup(
    input: &mut impl BufRead,
    out: &mut impl Write,
    paths: &Paths,
    interactive: bool,
) -> io::Result<()> {
    let config = paths.config_file();
    let token = paths.token_file();
    if !config.exists() && !token.exists() {
        return Ok(());
    }
    let dir = paths.dir().display();
    if !interactive {
        writeln!(
            out,
            "Left the Jira config and API token in {dir}. Delete that directory to remove them."
        )?;
        return Ok(());
    }
    write!(
        out,
        "Delete the Jira config and saved API token in {dir} too? [y/N] "
    )?;
    out.flush()?;
    let mut answer = String::new();
    let read = input.read_line(&mut answer)?;
    if read == 0 {
        writeln!(out)?;
    }
    if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        writeln!(out, "Kept them in {dir}.")?;
        return Ok(());
    }
    Config::delete(paths).map_err(io::Error::other)?;
    secret::delete(paths).map_err(io::Error::other)?;
    // Only if empty: anything else in there isn't ours to delete.
    let _ = std::fs::remove_dir(paths.dir());
    writeln!(out, "Deleted them.")
}
