//! `install` and `uninstall`: the terminal walkthrough that runs before any
//! client config is written, and the cleanup offered once the entries are gone.
//!
//! The hooks here are thin: they check for a terminal and wire up the real
//! stdin, stdout, home directory, HTTP client and MCP client list. Everything
//! they call takes those as arguments, so every path is tested with scripted
//! input and a [`crate::jira::fake::FakeJira`].
//!
//! | file | job |
//! |---|---|
//! | `prompt.rs` | line, hidden, yes/no and pick-one prompts; [`Stop`] |
//! | `site.rs` | URL trimming and the `serverInfo` check |
//! | `account.rs` | email, token, `/myself` and the who-is-this confirm |
//! | `projects.rs` | lookup by key or name, permissions, default pick |

pub mod account;
pub mod projects;
pub mod prompt;
pub mod site;

#[cfg(test)]
mod tests;

pub use prompt::{HiddenInput, Prompt, Stop, TerminalHidden};

use crate::jira::{Client, HttpJira};
use sml_mcps::cli::CommandResult;
use std::fmt;

/// An email and API token: HTTP Basic for Jira Cloud.
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub email: String,
    pub token: String,
}

/// Never prints the token, so a stray `{:?}` can't leak it.
impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("email", &self.email)
            .field("token", &"<hidden>")
            .finish()
    }
}

/// Builds a [`Client`] for a site: without credentials for `serverInfo`, with
/// them for everything after.
pub type Connect<'a> = dyn Fn(&str, Option<&Credentials>) -> Client + 'a;

/// The real [`Connect`]: [`HttpJira`].
pub fn connect_http(site: &str, credentials: Option<&Credentials>) -> Client {
    match credentials {
        Some(c) => Client::new(HttpJira::new(site, &c.email, &c.token)),
        None => Client::new(HttpJira::anonymous(site)),
    }
}

/// The `on_install` hook: walk the user through setup, then let the harness
/// write the client entries. An `Err` stops the install with nothing changed.
pub fn install(_args: &[String]) -> CommandResult {
    Err("sovran_jira install: the setup walkthrough is not built yet; no client was changed".into())
}

/// The `on_uninstall` hook, run after the harness has removed the client
/// entries: offer to delete the config and the token file.
pub fn uninstall(_args: &[String]) -> CommandResult {
    Err(
        "sovran_jira uninstall: config and token cleanup is not built yet; \
         ~/.sovran/jira was left in place"
            .into(),
    )
}

#[cfg(test)]
mod stub_tests {
    use super::*;

    #[test]
    fn test_install_refuses_until_the_walkthrough_exists() {
        let err = install(&[]).expect_err("a stub install must not succeed");
        assert!(err.to_string().contains("not built yet"), "{err}");
    }

    #[test]
    fn test_uninstall_refuses_until_cleanup_exists() {
        let err = uninstall(&[]).expect_err("a stub uninstall must not succeed");
        assert!(err.to_string().contains("not built yet"), "{err}");
    }
}
