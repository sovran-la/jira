//! [`AppContext`]: what every tool call is handed. It yields either a ready
//! [`Session`] (the config and a Jira client), or the reply every tool gives
//! instead of working.
//!
//! The real server reads the config and token from disk at the start of every
//! tool call (two small files), so rerunning `sovran_jira install` takes
//! effect on the next call: the gate's "then try again" and the 401's "rerun
//! install" both come true without restarting the client.
//!
//! The client built from them is kept and reused while the site, email and
//! token read are the ones it was built from, so calls share its connection
//! pool instead of each paying a new TCP and TLS handshake. Any of the three
//! changing builds a new one.

use super::stale::{Described, Told};
use crate::config::{Config, ConfigError, Paths};
use crate::jira::Client;
use crate::secret;
use crate::tools::gate;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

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
    /// What the agent was last told about the setup, when tracked (see
    /// [`AppContext::instructed`]).
    told: Option<Told>,
    /// Directories added with [`AppContext::protecting`].
    protected: Vec<PathBuf>,
}

enum Source {
    /// Fixed for the context's life: a ready session, or the text every tool
    /// replies with. Tests use this.
    Fixed(Result<Session, String>),
    /// Read from disk on every [`AppContext::session`] call.
    Disk {
        paths: Result<Paths, ConfigError>,
        connect: Box<Connect>,
        built: Mutex<Option<Built>>,
    },
}

/// The last client `connect` built, and what it was built from.
struct Built {
    site: String,
    email: String,
    token: String,
    client: Client,
}

impl Built {
    fn from(&self, config: &Config, token: &str) -> bool {
        self.site == config.site && self.email == config.email && self.token == token
    }
}

impl AppContext {
    /// Ready to call Jira through `client`. Tests pass a fake's client.
    pub fn ready(config: Config, client: Client) -> Self {
        Self {
            source: Source::Fixed(Ok(Session { config, client })),
            told: None,
            protected: Vec::new(),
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
            told: None,
            protected: Vec::new(),
        }
    }

    /// Read the config, then the token, from `paths` on every
    /// [`AppContext::session`] call, building the client with `connect` when
    /// the site, email or token differ from the last one built. Never fails:
    /// `serve` must start either way so the tools can say what's wrong.
    pub fn from_paths(
        paths: Result<Paths, ConfigError>,
        connect: impl Fn(&Config, &str) -> Client + Send + Sync + 'static,
    ) -> Self {
        Self {
            source: Source::Disk {
                paths,
                connect: Box::new(connect),
                built: Mutex::new(None),
            },
            told: None,
            protected: Vec::new(),
        }
    }

    /// The agent's instructions described `described` (`None`: they said
    /// nothing works yet). From then on, a successful reply built from a setup
    /// that lists differently carries the current list (see
    /// [`AppContext::setup_note`]).
    pub fn instructed(mut self, described: Option<Described>) -> Self {
        self.told = Some(Told::new(described));
        self
    }

    /// Also refuse to upload anything from `dir` (or under it) with
    /// `jira_attach`. A context [`AppContext::from_paths`] already protects
    /// its config directory; one made [`AppContext::ready`] protects only
    /// what is added here, so give it the directory the token lives in.
    pub fn protecting(mut self, dir: impl Into<PathBuf>) -> Self {
        self.protected.push(dir.into());
        self
    }

    /// Every directory `jira_attach` refuses to upload from: the config
    /// directory of a context read from disk (when its [`Paths`] resolved;
    /// when they didn't, every tool is gated and nothing is uploaded at all),
    /// then each added with [`AppContext::protecting`].
    pub fn protected_dirs(&self) -> Vec<&Path> {
        let config_dir = match &self.source {
            Source::Disk {
                paths: Ok(paths), ..
            } => Some(paths.dir()),
            _ => None,
        };
        config_dir
            .into_iter()
            .chain(self.protected.iter().map(PathBuf::as_path))
            .collect()
    }

    /// The note to add to a successful reply built from `session`, when the
    /// context is [`AppContext::instructed`] and the agent hasn't been told
    /// about this setup yet. Once given, it isn't given again for the same
    /// setup. At most one Jira call, for the projects' names.
    pub fn setup_note(&self, session: &Session) -> Option<String> {
        self.told.as_ref()?.note(session)
    }

    /// The session for one tool call, or the text every tool must reply with
    /// instead. From disk, a missing config or token is
    /// [`gate::NOT_SET_UP`]; one that exists but can't be used is its own fix
    /// (see [`gate`]), and `connect` isn't called.
    pub fn session(&self) -> Result<Session, String> {
        match &self.source {
            Source::Fixed(state) => state.clone(),
            Source::Disk {
                paths,
                connect,
                built,
            } => {
                let (config, token) = load(paths.as_ref())?;
                let client = reuse_or_connect(built, connect, &config, &token);
                Ok(Session { config, client })
            }
        }
    }
}

/// The config and token at `paths`, or the gate's reply.
fn load(paths: Result<&Paths, &ConfigError>) -> Result<(Config, String), String> {
    let paths = paths.map_err(gate::config_unusable)?;
    let config = match Config::load(paths) {
        Ok(Some(config)) => config,
        Ok(None) => return Err(gate::NOT_SET_UP.to_string()),
        Err(err) => return Err(gate::config_unusable(&err)),
    };
    match secret::read(paths) {
        Ok(Some(token)) => Ok((config, token)),
        Ok(None) => Err(gate::NOT_SET_UP.to_string()),
        Err(err) => Err(gate::token_unusable(&err)),
    }
}

/// The client `built` holds when it was built from `config`'s site and
/// email and `token`; otherwise a new one from `connect`, kept for next time.
/// A `connect` that panicked leaves the previous client in place.
fn reuse_or_connect(
    built: &Mutex<Option<Built>>,
    connect: &Connect,
    config: &Config,
    token: &str,
) -> Client {
    let mut built = built.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(built) = built.as_ref().filter(|built| built.from(config, token)) {
        return built.client.clone();
    }
    let client = connect(config, token);
    *built = Some(Built {
        site: config.site.clone(),
        email: config.email.clone(),
        token: token.to_string(),
        client: client.clone(),
    });
    client
}
