//! `install` and `uninstall`: the terminal walkthrough that runs before any
//! client config is written, and the cleanup offered once the entries are gone.
//!
//! The walkthrough itself (prompts, site check, account, projects) will live in
//! this directory's submodules. Until it does, both hooks refuse, so neither
//! command can report success without having done its part.

use sml_mcps::cli::CommandResult;

/// The `on_install` hook: walk the user through setup, then let the harness
/// write the client entries. An `Err` stops the install with nothing changed.
pub fn install(_args: &[String]) -> CommandResult {
    Err("sovran_jira install: the setup walkthrough is not built yet; no client was changed".into())
}

/// The `on_uninstall` hook, run after the harness has removed the client
/// entries: offer to delete the config and the token file.
pub fn uninstall(_args: &[String]) -> CommandResult {
    Err(
        "sovran_jira uninstall: config and token cleanup is not built yet; \
         ~/.sovran/jira was left in place"
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_install_refuses_until_the_walkthrough_exists() {
        let err = install(&[]).expect_err("a stub install must not succeed");
        assert!(err.to_string().contains("not built yet"), "{err}");
    }

    #[test]
    fn test_uninstall_refuses_until_cleanup_exists() {
        let err = uninstall(&[]).expect_err("a stub uninstall must not succeed");
        assert!(err.to_string().contains("not built yet"), "{err}");
    }
}
