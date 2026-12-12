//! `~/.sovran/jira/config.toml`: the site, the signed-in email, the user's
//! regular projects and the default one. Read at `serve` time, written whole by
//! `install` through a temp file and a rename. Never holds the token; that is
//! [`crate::secret`]'s.
//!
//! Everything is rooted at a [`Paths`], which defaults to `~/.sovran/jira/`
//! ([`Paths::from_home`]) and can be pointed anywhere ([`Paths::at`]), so no
//! test touches the real home directory.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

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

/// The only scheme a saved `site` may have.
const HTTPS: &str = "https://";

/// The first line of every config `install` writes, as the plan shows it.
const HEADER: &str = "# ~/.sovran/jira/config.toml - written by `sovran_jira install`\n";

/// Where `sovran_jira` keeps its config and token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    dir: PathBuf,
}

impl Paths {
    /// `$HOME/.sovran/jira`.
    pub fn from_home() -> Result<Self, ConfigError> {
        std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .map(|home| Self::at(PathBuf::from(home).join(STATE_DIR)))
            .ok_or(ConfigError::NoHome)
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

    /// An `https://` site, at least one project, and the default is one of
    /// them.
    ///
    /// The site is checked because every call sends the email and token as
    /// Basic auth: over plain `http://` (a hand edit; install always writes
    /// `https://`) that would put the token on the wire in clear.
    pub fn validate(&self) -> Result<(), String> {
        let host = self
            .site
            .get(..HTTPS.len())
            .filter(|scheme| scheme.eq_ignore_ascii_case(HTTPS))
            .map(|_| &self.site[HTTPS.len()..]);
        if host.is_none_or(|host| host.trim().is_empty()) {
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
