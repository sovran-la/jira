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
//! | `walkthrough.rs` | steps 1-5 in order, and the recap |
//! | `save.rs` | the token and config writes, and their rollback |
//! | `prompt.rs` | line, hidden, yes/no and pick-one prompts; [`Stop`] |
//! | `site.rs` | URL trimming and the `serverInfo` check |
//! | `account.rs` | email, token, `/myself` and the who-is-this confirm |
//! | `projects.rs` | lookup by key or name, permissions, default pick |
//! | `downloads.rs` | the download folder: asked, checked, made on save |
//! | `uninstall.rs` | the offer to delete the config and token |

pub mod account;
pub mod downloads;
pub mod projects;
pub mod prompt;
mod save;
pub mod site;
mod uninstall;
mod walkthrough;

#[cfg(test)]
mod tests;

pub use prompt::{HiddenInput, Prompt, Stop, TerminalHidden};
pub use uninstall::cleanup;
pub use walkthrough::{Setup, run};

use crate::config::Paths;
use crate::jira::{Client, HttpJira};
use sml_mcps::cli::{CommandResult, McpClient, all_clients};
use std::fmt;
use std::io::{self, IsTerminal};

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

/// Install asks questions, so stdin must be a terminal; refuse otherwise,
/// before anything is read or written.
pub fn require_terminal(stdin_is_terminal: bool) -> Result<(), Stop> {
    if stdin_is_terminal {
        Ok(())
    } else {
        Err(Stop::NotATerminal)
    }
}

/// Every `--client` value in the harness's arguments (`--client x` or
/// `--client=x`). The harness has already rejected unknown ones.
pub fn client_selectors(args: &[String]) -> Vec<String> {
    let mut selectors = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--client" {
            selectors.extend(args.next().cloned());
        } else if let Some(value) = arg.strip_prefix("--client=") {
            selectors.push(value.to_string());
        }
    }
    selectors
}

/// The names of the clients the harness will write to: those detected on
/// this machine, narrowed to `selectors` when there are any.
pub fn found_clients(clients: &[Box<dyn McpClient>], selectors: &[String]) -> Vec<String> {
    clients
        .iter()
        .filter(|client| client.detect())
        .filter(|client| {
            selectors.is_empty() || selectors.iter().any(|s| client.matches_selector(s))
        })
        .map(|client| client.name().to_string())
        .collect()
}

/// The `on_install` hook: walk the user through setup, then let the harness
/// write the client entries. An `Err` stops the install with nothing changed.
pub fn install(args: &[String]) -> CommandResult {
    let stdin = io::stdin();
    require_terminal(stdin.is_terminal())?;
    let home = crate::config::home()?;
    let paths = Paths::from_home()?;
    let clients = found_clients(&all_clients(), &client_selectors(args));
    let setup = Setup {
        paths: &paths,
        connect: &connect_http,
        clients: &clients,
        home: &home,
    };
    run(
        &mut stdin.lock(),
        &mut io::stdout().lock(),
        &mut TerminalHidden,
        &setup,
    )?;
    Ok(())
}

/// The `on_uninstall` hook, run after the harness has removed the client
/// entries: offer to delete the config and the token file.
pub fn uninstall(_args: &[String]) -> CommandResult {
    let paths = Paths::from_home()?;
    let stdin = io::stdin();
    let interactive = stdin.is_terminal();
    cleanup(
        &mut stdin.lock(),
        &mut io::stdout().lock(),
        &paths,
        interactive,
    )?;
    Ok(())
}
