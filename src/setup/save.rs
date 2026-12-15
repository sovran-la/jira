//! The save after the recap's yes: the download folder, the token, then the
//! config, undone as far as it can be when any of them fails.

use super::prompt::Stop;
use crate::config::{
    Config, ConfigError, Paths, missing_dirs, remove_empty_dirs, remove_if_present, write_atomic,
};
use crate::secret::{self, SecretError};
use std::path::Path;

/// Write the token, then the config. Each write is atomic, so a failed one
/// leaves its own file as it was; if the config fails after the token was
/// written, the token goes back to what it was (or away, if there was none).
/// On failure, every directory this created (`~/.sovran/jira`, and
/// `~/.sovran` too on a first install) is removed again if it is empty, so a
/// failed first save leaves nothing behind.
///
/// The config's download folder is created first, with its missing parents,
/// at the user's own permissions (it holds their downloads, not the token).
/// If anything after fails, the folders this created are removed again if
/// still empty.
pub(super) fn save(paths: &Paths, config: &Config, token: &str) -> Result<(), Stop> {
    let downloads = config.download_dir.as_deref().map(Path::new);
    let created = downloads.map(missing_dirs).unwrap_or_default();
    if let Some(dir) = downloads
        && let Err(err) = std::fs::create_dir_all(dir)
    {
        remove_empty_dirs(&created);
        return Err(Stop::Failed(format!(
            "Couldn't create the download folder {}: {err}.",
            dir.display()
        )));
    }
    let result = save_with(paths, || secret::write(paths, token), || config.save(paths));
    if result.is_err() {
        remove_empty_dirs(&created);
    }
    result
}

/// [`save`] with the two writes passed in, so a test can fail either one
/// after it has created the directories.
pub(super) fn save_with(
    paths: &Paths,
    write_token: impl FnOnce() -> Result<(), SecretError>,
    write_config: impl FnOnce() -> Result<(), ConfigError>,
) -> Result<(), Stop> {
    let created = missing_dirs(paths.dir());
    let remove_new_dirs = || remove_empty_dirs(&created);
    let token_file = paths.token_file();
    let token_before = std::fs::read(&token_file).ok();
    if let Err(err) = write_token() {
        remove_new_dirs();
        return Err(Stop::Failed(format!("Couldn't save the API token: {err}.")));
    }
    let Err(err) = write_config() else {
        return Ok(());
    };
    let message = format!("Couldn't save the config: {err}.");
    let restored = match token_before {
        Some(bytes) => write_atomic(&token_file, &bytes, secret::TOKEN_MODE),
        None => remove_if_present(&token_file),
    };
    match restored {
        Ok(()) => {
            remove_new_dirs();
            Err(Stop::Failed(message))
        }
        Err(err) => Err(Stop::SaveFailed(format!(
            "{message} Putting the previous API token back also failed ({err}); \
             check {} by hand.",
            token_file.display()
        ))),
    }
}
