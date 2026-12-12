//! `health`: the config parses, the token file exists with mode `0600`,
//! `/myself` answers, and each configured project is reachable. Exits non-zero
//! only on checks that would break a tool call.

use sml_mcps::cli::CommandResult;

/// The `on_health` hook. Refuses until the checks exist, so a script cannot
/// mistake an unchecked machine for a healthy one.
pub fn run(_args: &[String]) -> CommandResult {
    Err("sovran_jira health: the checks are not built yet; nothing was verified".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_health_refuses_until_the_checks_exist() {
        let err = run(&[]).expect_err("a stub health check must not pass");
        assert!(err.to_string().contains("not built yet"), "{err}");
    }
}
