//! Tool registration, and `serve`: speak MCP on stdio until the client hangs
//! up. One process per client, started and stopped by the client; there is
//! nothing shared between sessions, so there is no daemon.
//!
//! The config and token are read at the start of every tool call, so
//! rerunning `install` takes effect without restarting the client. Missing
//! or unusable, the server still starts and every tool says what to do (see
//! [`crate::tools::gate`]). The `instructions` are computed once, at start;
//! the first reply after the setup they list changes carries the new list
//! (see [`stale`]).

mod context;
mod instructions;
mod stale;

#[cfg(test)]
mod elicit_tests;
#[cfg(test)]
mod instructions_tests;
#[cfg(test)]
mod reuse_tests;
#[cfg(test)]
mod stale_quiet_tests;
#[cfg(test)]
mod stale_tests;
#[cfg(test)]
mod startup_tests;
#[cfg(test)]
mod tests;

pub use context::{AppContext, Connect, Session};
pub use instructions::{instructions, project_names};
pub use stale::Described;

use crate::config::{Config, ConfigError, Paths};
use crate::jira::{Client, HttpJira};
use sml_mcps::cli::CommandResult;
use sml_mcps::{Server, ServerConfig, StdioTransport};
use std::time::Duration;

/// Connect and end-to-end timeout of the one call made before `serve` reads
/// stdin (the project-name lookup). A blackholed or stalled site must not
/// hold up the client's `initialize` for the regular call timeouts.
pub const STARTUP_TIMEOUT: Duration = Duration::from_secs(3);

/// The server, with every tool registered and `instructions` sent at
/// initialize.
pub fn build_server(instructions: String) -> sml_mcps::Result<Server<AppContext>> {
    let mut server = Server::new(ServerConfig {
        name: crate::SERVER_NAME.to_string(),
        version: crate::SERVER_VERSION.to_string(),
        title: Some("Sovran Jira".to_string()),
        instructions: Some(instructions),
        ..Default::default()
    });
    crate::tools::register_all(&mut server)?;
    Ok(server)
}

/// The real client for a loaded config and token.
fn connect(config: &Config, token: &str) -> Client {
    Client::new(HttpJira::new(&config.site, &config.email, token))
}

/// The client for the startup lookup: [`connect`], bounded by
/// [`STARTUP_TIMEOUT`].
fn connect_at_startup(config: &Config, token: &str) -> Client {
    Client::new(HttpJira::with_timeouts(
        &config.site,
        &config.email,
        token,
        STARTUP_TIMEOUT,
        STARTUP_TIMEOUT,
    ))
}

/// The `instructions` `serve` sends, from the setup at `paths`, its one
/// Jira call bounded by [`STARTUP_TIMEOUT`].
pub fn startup_instructions(paths: Result<Paths, ConfigError>) -> String {
    startup(paths).0
}

/// [`startup_instructions`], and what they described (see
/// [`AppContext::instructed`]). Through a context of its own, so that
/// short-timeout client is never the one tool calls reuse.
pub fn startup(paths: Result<Paths, ConfigError>) -> (String, Option<Described>) {
    instructions::described_instructions(&AppContext::from_paths(paths, connect_at_startup))
}

/// The `on_serve` hook: build the server and run it on stdio, reading the
/// setup from the home directory on every tool call.
pub fn serve(_args: &[String]) -> CommandResult {
    let (instructions, described) = startup(Paths::from_home());
    let mut server = build_server(instructions)?;
    let context = AppContext::from_paths(Paths::from_home(), connect).instructed(described);

    eprintln!("{} {} starting", crate::SERVER_NAME, crate::SERVER_VERSION);
    server.start(StdioTransport::new(), context)?;
    eprintln!("{} shutting down", crate::SERVER_NAME);

    Ok(())
}
