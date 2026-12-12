//! Tool registration, and `serve`: speak MCP on stdio until the client hangs
//! up. One process per client, started and stopped by the client; there is
//! nothing shared between sessions, so there is no daemon.
//!
//! The config and token are read at the start of every tool call, so
//! rerunning `install` takes effect without restarting the client. Missing
//! or unusable, the server still starts and every tool says what to do (see
//! [`crate::tools::gate`]). The `instructions` are computed once, at start.

mod context;
mod instructions;

#[cfg(test)]
mod tests;

pub use context::{AppContext, Connect, Session};
pub use instructions::{instructions, project_names};

use crate::config::{Config, Paths};
use crate::jira::{Client, HttpJira};
use sml_mcps::cli::CommandResult;
use sml_mcps::{Server, ServerConfig, StdioTransport};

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

/// The `on_serve` hook: build the server and run it on stdio, reading the
/// setup from the home directory on every tool call.
pub fn serve(_args: &[String]) -> CommandResult {
    let context = AppContext::from_paths(Paths::from_home(), connect);
    let mut server = build_server(instructions(&context))?;

    eprintln!("{} {} starting", crate::SERVER_NAME, crate::SERVER_VERSION);
    server.start(StdioTransport::new(), context)?;
    eprintln!("{} shutting down", crate::SERVER_NAME);

    Ok(())
}
