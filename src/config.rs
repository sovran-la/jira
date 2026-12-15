//! `~/.sovran/jira/config.toml`: the site, the signed-in email, the user's
//! regular projects and the default one, and where attachments download to.
//! Read at `serve` time, written whole by `install` through a temp file and a
//! rename. Never holds the token; that is [`crate::secret`]'s.
//!
//! Everything is rooted at a [`Paths`], which defaults to `~/.sovran/jira/`
//! ([`Paths::from_home`]) and can be pointed anywhere ([`Paths::at`]), so no
//! test touches the real home directory.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod download_tests;
mod fs;
#[cfg(test)]
mod site_tests;
#[cfg(test)]
pub(crate) mod test_dir;
#[cfg(test)]
mod tests;

pub(crate) use fs::{ensure_dir, missing_dirs, remove_empty_dirs, remove_if_present, write_atomic};

/// Where the state lives, relative to the home directory.
pub const STATE_DIR: &str = ".sovran/jira";

/// File name of the config inside the state directory.
pub const CONFIG_FILE_NAME: &str = "config.toml";

/// File name of the API token inside the state directory.
pub const TOKEN_FILE_NAME: &str = "token";

/// The scheme a saved `site` must have, except on loopback.
const HTTPS: &str = "https://";

/// Plain http, allowed only for a loopback host (see [`Config::validate`]).
const HTTP: &str = "http://";

/// Where attachments download to when the config names no `download_dir`
/// (every config 0.1 wrote), relative to the home directory.
pub const DEFAULT_DOWNLOAD_DIR: &str = "Downloads/sovran_jira";

/// The first line of every config `install` writes, as the plan shows it.
const HEADER: &str = "# ~/.sovran/jira/config.toml - written by `sovran_jira install`\n";

/// Where `sovran_jira` keeps its config and token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    dir: PathBuf,
}

/// `$HOME`, when it is set and not empty.
pub fn home() -> Result<PathBuf, ConfigError> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .ok_or(ConfigError::NoHome)
}

/// `<home>/Downloads/sovran_jira`: see [`DEFAULT_DOWNLOAD_DIR`].
pub fn default_download_dir(home: &Path) -> PathBuf {
    home.join(DEFAULT_DOWNLOAD_DIR)
}

impl Paths {
    /// `$HOME/.sovran/jira`.
    pub fn from_home() -> Result<Self, ConfigError> {
        home().map(|home| Self::at(home.join(STATE_DIR)))
    }

    /// Rooted at `dir` instead of the home directory.
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The state directory itself.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// `<dir>/config.toml`.
    pub fn config_file(&self) -> PathBuf {
        self.dir.join(CONFIG_FILE_NAME)
    }

    /// `<dir>/token`.
    pub fn token_file(&self) -> PathBuf {
        self.dir.join(TOKEN_FILE_NAME)
    }
}

/// The contents of `config.toml`, exactly the plan's shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Scheme and host only, e.g. `https://acme.atlassian.net`.
    pub site: String,
    /// The email the user signs in to Jira with; half of Basic auth.
    pub email: String,
    /// Used when a call names no project. Always one of [`Config::projects`].
    pub default_project: String,
    /// Keys of the user's regular projects, never empty.
    pub projects: Vec<String>,
    /// An absolute path; attachments download into `<download_dir>/<KEY>/`.
    /// Absent from configs 0.1 wrote, which get [`default_download_dir`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_dir: Option<String>,
}

impl Config {
    /// Read `<dir>/config.toml`. `Ok(None)` when it doesn't exist; an error
    /// naming the path when it can't be read, doesn't parse, or fails
    /// [`Config::validate`].
    pub fn load(paths: &Paths) -> Result<Option<Self>, ConfigError> {
        let path = paths.config_file();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(ConfigError::Io { path, source }),
        };
        let config: Self = toml::from_str(&text).map_err(|err| ConfigError::Parse {
            path: path.clone(),
            message: err.message().to_string(),
        })?;
        config
            .validate()
            .map_err(|message| ConfigError::Invalid { path, message })?;
        Ok(Some(config))
    }

    /// Validate, then write `<dir>/config.toml` through a temp file and a
    /// rename, creating the directory `0700` if needed. An invalid config is
    /// refused rather than written.
    pub fn save(&self, paths: &Paths) -> Result<(), ConfigError> {
        let path = paths.config_file();
        self.validate().map_err(|message| ConfigError::Invalid {
            path: path.clone(),
            message,
        })?;
        let body = toml::to_string(self).map_err(|err| ConfigError::Invalid {
            path: path.clone(),
            message: err.to_string(),
        })?;
        let text = format!("{HEADER}{body}");
        ensure_dir(paths.dir()).map_err(|source| ConfigError::Io {
            path: paths.dir().to_path_buf(),
            source,
        })?;
        write_atomic(&path, text.as_bytes(), 0o600)
            .map_err(|source| ConfigError::Io { path, source })
    }

    /// Remove `<dir>/config.toml`. Deleting a missing file is not an error.
    pub fn delete(paths: &Paths) -> Result<(), ConfigError> {
        let path = paths.config_file();
        remove_if_present(&path).map_err(|source| ConfigError::Io { path, source })
    }

    /// Where attachments download to: `download_dir`, or without one
    /// [`default_download_dir`] under `home`. A `download_dir` that isn't an
    /// absolute path (a hand edit; install writes absolute ones) is refused
    /// rather than resolved against wherever the server happens to run.
    pub fn download_dir(&self, home: Option<&Path>) -> Result<PathBuf, String> {
        match self.download_dir.as_deref() {
            Some(dir) if Path::new(dir).is_absolute() => Ok(PathBuf::from(dir)),
            Some(dir) => Err(format!(
                "`download_dir` {dir:?} in config.toml isn't an absolute path; rerun \
                 `sovran_jira install` to set it"
            )),
            None => home.map(default_download_dir).ok_or_else(|| {
                "config.toml sets no `download_dir`, and $HOME isn't set to find the \
                 default ~/Downloads/sovran_jira; rerun `sovran_jira install` to set it"
                    .to_string()
            }),
        }
    }

    /// An `https://` site, at least one project, and the default is one of
    /// them.
    ///
    /// The site is checked because every call sends the email and token as
    /// Basic auth: over plain `http://` (a hand edit; install always writes
    /// `https://`) that would put the token on the wire in clear. The one
    /// exception is a loopback host (`127.0.0.1`, `[::1]`, `localhost`),
    /// where nothing leaves the machine; local test stubs rely on it.
    pub fn validate(&self) -> Result<(), String> {
        let https = strip_scheme(&self.site, HTTPS).is_some_and(|host| !host.trim().is_empty());
        let loopback = strip_scheme(&self.site, HTTP).is_some_and(is_loopback);
        if !https && !loopback {
            return Err(format!(
                "`site` {:?} must be an https:// address, like \"https://acme.atlassian.net\": \
                 the API token is sent with every call and must not go over plain http",
                self.site
            ));
        }
        if self.projects.is_empty() {
            return Err("`projects` is empty; at least one project is required".into());
        }
        if !self.projects.contains(&self.default_project) {
            return Err(format!(
                "`default_project` {:?} is not one of `projects` {:?}",
                self.default_project, self.projects
            ));
        }
        Ok(())
    }
}

/// What follows `scheme` in `site`, matched case-insensitively.
fn strip_scheme<'a>(site: &'a str, scheme: &str) -> Option<&'a str> {
    site.get(..scheme.len())
        .filter(|found| found.eq_ignore_ascii_case(scheme))
        .map(|_| &site[scheme.len()..])
}

/// Whether `authority` (host, optional port, optional path) names a loopback
/// host exactly: `127.0.0.1`, `[::1]` or `localhost`, not a longer name that
/// merely starts with one. Any userinfo (`user@`) is refused outright: in
/// `localhost:80@acme.com` the host is `acme.com`.
fn is_loopback(authority: &str) -> bool {
    let authority = authority.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(rest) => match rest.split_once(']') {
            Some((inner, port)) if port.is_empty() || port.starts_with(':') => inner,
            _ => return false,
        },
        None => authority.split(':').next().unwrap_or_default(),
    };
    host == "127.0.0.1" || host == "::1" || host.eq_ignore_ascii_case("localhost")
}

/// Why the config couldn't be found, read, parsed or written.
#[derive(Debug)]
pub enum ConfigError {
    /// `$HOME` is unset or empty, so there is nowhere to look.
    NoHome,
    /// Reading or writing `path` failed.
    Io { path: PathBuf, source: io::Error },
    /// `path` isn't valid TOML of the expected shape.
    Parse { path: PathBuf, message: String },
    /// `path` parsed, but breaks a rule (see [`Config::validate`]).
    Invalid { path: PathBuf, message: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rerun = "rerun `sovran_jira install` to rewrite it";
        match self {
            Self::NoHome => f.write_str("could not find the home directory: $HOME is not set"),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Parse { path, message } => {
                write!(
                    f,
                    "{} is not a valid config ({message}); {rerun}",
                    path.display()
                )
            }
            Self::Invalid { path, message } => {
                write!(f, "{}: {message}; {rerun}", path.display())
            }
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
