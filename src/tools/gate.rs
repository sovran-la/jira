//! The replies a tool gives instead of doing its work: when nothing is set
//! up, when the saved setup can't be used, and when Jira rejects the token.
//!
//! None of them is an `isError` result. Each is an instruction for the agent
//! to relay to the user, and some clients hide or retry tool errors.

use crate::config::ConfigError;
use crate::secret::SecretError;

/// The plan's "When nothing is configured" reply, word for word: the config
/// or the token is missing.
pub const NOT_SET_UP: &str = "sovran_jira hasn't been set up on this computer yet. \
Ask the user to run sovran_jira install in a terminal and follow the prompts, then try again.";

/// The config exists but can't be used (unreadable, not valid TOML, fails
/// validation), or there is no home directory to find it in. Rerunning
/// `install` rewrites it, which the config error's own text says.
pub fn config_unusable(err: &ConfigError) -> String {
    format!(
        "sovran_jira can't use its saved setup. Ask the user to fix this in a terminal, \
         then try again: {err}"
    )
}

/// The token file exists but can't be used. The plan's gate covers a
/// *missing* token; a token that is present but refused (group- or
/// world-readable, empty, unreadable) gets the same non-error shape, with the
/// secret error's own fix (`chmod 600 <path>`, or rerun install) in it,
/// because sending the user to reinstall over a permissions slip would
/// replace a good token for nothing.
pub fn token_unusable(err: &SecretError) -> String {
    format!(
        "sovran_jira can't use its saved Jira API token. Ask the user to fix this in a \
         terminal, then try again: {err}"
    )
}
