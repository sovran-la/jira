//! Tool registration, and `serve`: speak MCP on stdio until the client hangs
//! up. One process per client, started and stopped by the client; there is
//! nothing shared between sessions, so there is no daemon.

use sml_mcps::cli::CommandResult;
use sml_mcps::{Server, ServerConfig, StdioTransport};

/// What every tool call is handed. Empty until the config and the Jira client
/// land; tools will read both from here.
pub struct AppContext;

/// The server, with every tool registered. There are none yet.
pub fn build_server() -> sml_mcps::Result<Server<AppContext>> {
    Ok(Server::new(ServerConfig {
        name: crate::SERVER_NAME.to_string(),
        version: crate::SERVER_VERSION.to_string(),
        title: Some("Sovran Jira".to_string()),
        ..Default::default()
    }))
}

/// The `on_serve` hook: build the server and run it on stdio.
pub fn serve(_args: &[String]) -> CommandResult {
    let mut server = build_server()?;

    eprintln!("{} {} starting", crate::SERVER_NAME, crate::SERVER_VERSION);
    server.start(StdioTransport::new(), AppContext)?;
    eprintln!("{} shutting down", crate::SERVER_NAME);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_server_builds() {
        build_server().expect("the server builds");
    }
}
