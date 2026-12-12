//! [`AppContext`]: what every tool call is handed. Either a ready
//! [`Session`] (the config and a Jira client), or the reply every tool gives
//! instead of working.

use crate::config::{Config, ConfigError, Paths};
use crate::jira::Client;
use crate::secret;
use crate::tools::gate;

/// The config and the client built from it, loaded once at `serve` start.
pub struct Session {
    pub config: Config,
    pub client: Client,
}

/// Shared by every tool call.
pub struct AppContext {
    state: State,
}

enum State {
    Ready(Session),
    /// Every tool returns this text, not as an error, and sends nothing.
    Gated(String),
}

impl AppContext {
    /// Ready to call Jira through `client`. Tests pass a fake's client.
    pub fn ready(config: Config, client: Client) -> Self {
        Self {
            state: State::Ready(Session { config, client }),
        }
    }

    /// Nothing is set up: every tool replies [`gate::NOT_SET_UP`].
    pub fn not_set_up() -> Self {
        Self::gated(gate::NOT_SET_UP)
    }

    /// Every tool replies `message` and does nothing else.
    pub fn gated(message: impl Into<String>) -> Self {
        Self {
            state: State::Gated(message.into()),
        }
    }

    /// Load the config, then the token, from `paths`, and build the client
    /// with `connect`. A missing config or token is [`AppContext::not_set_up`];
    /// one that exists but can't be used is gated with its own fix (see
    /// [`gate`]). Never fails: `serve` must start either way so the tools can
    /// say what's wrong.
    pub fn load(
        paths: Result<Paths, ConfigError>,
        connect: impl FnOnce(&Config, &str) -> Client,
    ) -> Self {
        let paths = match paths {
            Ok(paths) => paths,
            Err(err) => return Self::gated(gate::config_unusable(&err)),
        };
        let config = match Config::load(&paths) {
            Ok(Some(config)) => config,
            Ok(None) => return Self::not_set_up(),
            Err(err) => return Self::gated(gate::config_unusable(&err)),
        };
        match secret::read(&paths) {
            Ok(Some(token)) => {
                let client = connect(&config, &token);
                Self::ready(config, client)
            }
            Ok(None) => Self::not_set_up(),
            Err(err) => Self::gated(gate::token_unusable(&err)),
        }
    }

    /// The session, or the text every tool must reply with instead.
    pub fn session(&self) -> Result<&Session, &str> {
        match &self.state {
            State::Ready(session) => Ok(session),
            State::Gated(message) => Err(message),
        }
    }
}
