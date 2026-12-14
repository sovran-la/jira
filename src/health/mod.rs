//! `health`: the config parses, the token file exists with mode `0600`,
//! `/myself` answers, and each configured project is reachable. One line per
//! check.
//!
//! Exits non-zero only on checks that would break a tool call:
//!
//! | check | fails when | only warns when |
//! |---|---|---|
//! | config | missing, unreadable, or invalid | |
//! | token | missing, empty, or readable by others | |
//! | `/myself` | anything but a 200 | |
//! | default project | not reachable (no browse permission, gone, or the check errored) | no permission to create issues |
//! | other projects | | not reachable, or no permission to create issues |
//!
//! Every call that names no project uses the default, so losing it breaks
//! tools; losing another project only breaks calls that name it. Missing
//! create permission is a warning everywhere, as it is at install: search,
//! view, comment and the rest still work.
//!
//! A check that needs an earlier one to pass is skipped, not failed, so one
//! cause is reported once.

use crate::config::{Config, Paths};
use crate::jira::ErrorKind;
use crate::secret;
use crate::setup::{Connect, Credentials, connect_http};
use sml_mcps::cli::CommandResult;
use std::io::{self, Write};

#[cfg(test)]
mod tests;

/// How a check went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Warn,
    Fail,
    Skip,
}

impl Status {
    fn tag(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Fail => "FAIL",
            Self::Skip => "skip",
        }
    }
}

/// Counts of what [`check`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    pub failures: usize,
    pub warnings: usize,
}

/// The `on_health` hook: [`check`] the real state directory and Jira.
pub fn run(_args: &[String]) -> CommandResult {
    let paths = Paths::from_home()?;
    let summary = check(&mut io::stdout().lock(), &paths, &connect_http)?;
    verdict(summary)
}

/// `Err` when anything failed; warnings alone pass.
pub fn verdict(summary: Summary) -> CommandResult {
    match summary.failures {
        0 => Ok(()),
        1 => Err("1 health check failed".into()),
        n => Err(format!("{n} health checks failed").into()),
    }
}

/// Run every check against `paths` and the site its config names, printing
/// one line each and a closing summary.
pub fn check(out: &mut impl Write, paths: &Paths, connect: &Connect<'_>) -> io::Result<Summary> {
    let mut report = Report {
        out,
        summary: Summary::default(),
    };
    let install = "run `sovran_jira install` to set it up";

    let config = match Config::load(paths) {
        Ok(Some(config)) => {
            let text = format!(
                "config: {} ({}, projects {}, default {})",
                paths.config_file().display(),
                config.site,
                config.projects.join(", "),
                config.default_project
            );
            report.line(Status::Ok, text)?;
            Some(config)
        }
        Ok(None) => {
            let text = format!(
                "config: {} doesn't exist; {install}",
                paths.config_file().display()
            );
            report.line(Status::Fail, text)?;
            None
        }
        Err(err) => {
            report.line(Status::Fail, format!("config: {err}"))?;
            None
        }
    };

    let token = match secret::read(paths) {
        Ok(Some(token)) => {
            report.line(Status::Ok, token_line(paths))?;
            Some(token)
        }
        Ok(None) => {
            let text = format!(
                "token: {} doesn't exist; {install}",
                paths.token_file().display()
            );
            report.line(Status::Fail, text)?;
            None
        }
        Err(err) => {
            report.line(Status::Fail, format!("token: {err}"))?;
            None
        }
    };

    let (Some(config), Some(token)) = (config, token) else {
        report.line(
            Status::Skip,
            "Jira sign-in and projects: need the config and token",
        )?;
        return report.finish();
    };
    let credentials = Credentials {
        email: config.email.clone(),
        token,
    };
    let client = connect(&config.site, Some(&credentials));

    match client.myself() {
        Ok(user) => {
            let email = user.email_address.unwrap_or_else(|| config.email.clone());
            let text = format!(
                "signed in: {} ({email}) on {}",
                user.display_name, config.site
            );
            report.line(Status::Ok, text)?;
        }
        Err(err) => {
            let text = match err.kind {
                ErrorKind::Unauthorized => "signed in: Jira rejected the saved email and API \
                    token, or the token has expired; run `sovran_jira install` to replace it"
                    .to_string(),
                ErrorKind::SignInLocked => format!(
                    "signed in: Jira has locked sign-in for this account behind a CAPTCHA \
                     after too many failed attempts; the token may still be fine. Sign in to \
                     {} once in a browser to clear it, then run `sovran_jira health` again",
                    config.site
                ),
                _ => format!("signed in: {err}"),
            };
            report.line(Status::Fail, text)?;
            report.line(Status::Skip, "projects: need a working sign-in")?;
            return report.finish();
        }
    }

    for key in &config.projects {
        let is_default = *key == config.default_project;
        let name = if is_default {
            format!("project {key} (default)")
        } else {
            format!("project {key}")
        };
        let unreachable = if is_default {
            Status::Fail
        } else {
            Status::Warn
        };
        let (status, text) = match client.my_permissions(key) {
            Ok(p) if !p.can_browse() => (unreachable, "this account can't browse it".to_string()),
            Ok(p) if !p.can_create_issues() => (
                Status::Warn,
                "reachable, but this account can't create issues in it".to_string(),
            ),
            Ok(_) => (Status::Ok, "reachable, can create issues".to_string()),
            Err(err) => (unreachable, err.to_string()),
        };
        report.line(status, format!("{name}: {text}"))?;
    }
    report.finish()
}

/// `token: <path> (mode 0400)`, with the mode the file has: `secret::read`
/// accepts any owner-only mode, not just the `0600` install writes. No mode
/// where the platform has none, or if the file went away since the read.
fn token_line(paths: &Paths) -> String {
    let path = paths.token_file();
    match token_mode(&path) {
        Some(mode) => format!("token: {} (mode {mode:04o})", path.display()),
        None => format!("token: {}", path.display()),
    }
}

#[cfg(unix)]
fn token_mode(path: &std::path::Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    let metadata = std::fs::metadata(path).ok()?;
    Some(metadata.permissions().mode() & 0o777)
}

#[cfg(not(unix))]
fn token_mode(_path: &std::path::Path) -> Option<u32> {
    None
}

struct Report<'a, W: Write> {
    out: &'a mut W,
    summary: Summary,
}

impl<W: Write> Report<'_, W> {
    fn line(&mut self, status: Status, text: impl AsRef<str>) -> io::Result<()> {
        match status {
            Status::Fail => self.summary.failures += 1,
            Status::Warn => self.summary.warnings += 1,
            Status::Ok | Status::Skip => {}
        }
        writeln!(self.out, "{:<5} {}", status.tag(), text.as_ref())
    }

    fn finish(self) -> io::Result<Summary> {
        let Summary { failures, warnings } = self.summary;
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        let closing = match (failures, warnings) {
            (0, 0) => "All checks passed.".to_string(),
            (0, w) => format!("Passed, with {}.", plural(w, "warning")),
            (f, 0) => format!("{} failed.", plural(f, "check")),
            (f, w) => format!(
                "{} failed, and {}.",
                plural(f, "check"),
                plural(w, "warning")
            ),
        };
        writeln!(self.out, "{closing}")?;
        Ok(self.summary)
    }
}
