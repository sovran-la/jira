//! [`AppContext`]: what every tool call is handed. It yields either a ready
//! [`Session`] (the config and a Jira client), or the reply every tool gives
//! instead of working.
//!
//! The real server reads the config and token from disk at the start of every
//! tool call (two small files), so rerunning `sovran_jira install` takes
//! effect on the next call: the gate's "then try again" and the 401's "rerun
//! install" both come true without restarting the client.

use crate::config::{Config, ConfigError, Paths};
use crate::jira::Client;
use crate::secret;
use crate::tools::gate;

/// The config and the client built from it, for one tool call.
#[derive(Clone)]
pub struct Session {
    pub config: Config,
    pub client: Client,
}

/// Builds the client for a loaded config and token. The server passes the
/// real `HttpJira` one; tests pass one that records what it was given.
pub type Connect = dyn Fn(&Config, &str) -> Client + Send + Sync;

/// Shared by every tool call.
pub struct AppContext {
    source: Source,
}

enum Source {
    /// Fixed for the context's life: a ready session, or the text every tool
    /// replies with. Tests use this.
    Fixed(Result<Session, String>),
    /// Read from disk on every [`AppContext::session`] call.
    Disk {
        paths: Result<Paths, ConfigError>,
        connect: Box<Connect>,
    },
}

impl AppContext {
    /// Ready to call Jira through `client`. Tests pass a fake's client.
    pub fn ready(config: Config, client: Client) -> Self {
        Self {
            source: Source::Fixed(Ok(Session { config, client })),
        }
    }

    /// Nothing is set up: every tool replies [`gate::NOT_SET_UP`].
    pub fn not_set_up() -> Self {
        Self::gated(gate::NOT_SET_UP)
    }

    /// Every tool replies `message` and does nothing else.
    pub fn gated(message: impl Into<String>) -> Self {
        Self {
            source: Source::Fixed(Err(message.into())),
        }
    }

    /// Read the config, then the token, from `paths` on every
    /// [`AppContext::session`] call, building the client with `connect`.
    /// Never fails: `serve` must start either way so the tools can say what's
    /// wrong.
    pub fn from_paths(
        paths: Result<Paths, ConfigError>,
        connect: impl Fn(&Config, &str) -> Client + Send + Sync + 'static,
    ) -> Self {
        Self {
            source: Source::Disk {
                paths,
                connect: Box::new(connect),
            },
        }
    }

    /// The session for one tool call, or the text every tool must reply with
    /// instead. From disk, a missing config or token is
    /// [`gate::NOT_SET_UP`]; one that exists but can't be used is its own fix
    /// (see [`gate`]), and `connect` isn't called.
    pub fn session(&self) -> Result<Session, String> {
        match &self.source {
            Source::Fixed(state) => state.clone(),
            Source::Disk { paths, connect } => load(paths.as_ref(), connect),
        }
    }
}

fn load(paths: Result<&Paths, &ConfigError>, connect: &Connect) -> Result<Session, String> {
    let paths = paths.map_err(gate::config_unusable)?;
    let config = match Config::load(paths) {
        Ok(Some(config)) => config,
        Ok(None) => return Err(gate::NOT_SET_UP.to_string()),
        Err(err) => return Err(gate::config_unusable(&err)),
    };
    match secret::read(paths) {
        Ok(Some(token)) => {
            let client = connect(&config, &token);
            Ok(Session { config, client })
        }
        Ok(None) => Err(gate::NOT_SET_UP.to_string()),
        Err(err) => Err(gate::token_unusable(&err)),
    }
}
